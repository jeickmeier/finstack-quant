//! Public-API example: return-floor (guaranteed minimum MOIC / XIRR).
//!
//! This integration test doubles as a readable example script demonstrating
//! how to declare, price, and verify a private-credit-style loan with a return
//! floor. It uses **only** public APIs — no `pub(crate)` internals.
//!
//! # What is a return floor?
//!
//! A return floor is an **issuer-side, call-protection-only** term. It
//! guarantees that on any early issuer-called or prepaid redemption, the
//! investor's realized MOIC or XIRR (measured from issue date and issue price)
//! meets a stated target. It does **not** guarantee the held-to-maturity return
//! — the maturity path is always unfloored.
//!
//! # Scenario
//!
//! - 5-year private-credit loan, $1,000,000 notional, 10% annual coupon.
//! - 1.25× MOIC floor, active from year 2 onward (2-year no-call period).
//! - Priced flat at a 6% discount rate.
//! - The floor is an exercise right, so the loan prices on the rates-only
//!   Hull-White tree, which needs an explicit short-rate model: κ = 3%/yr and
//!   σ = 100 bp/yr through `model_config.hw1f_mean_reversion` / `hw1f_sigma`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorSpec,
};
use time::macros::date;

/// Build a flat continuously-compounded discount curve (Act/365F knots).
fn flat_curve(id: &str, rate: f64, as_of: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 1.0)
                    .expect("continuous zero rate"),
            ),
            (
                2.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 2.0)
                    .expect("continuous zero rate"),
            ),
            (
                3.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 3.0)
                    .expect("continuous zero rate"),
            ),
            (
                5.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 5.0)
                    .expect("continuous zero rate"),
            ),
            (
                10.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 10.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

/// Attach the Hull-White short-rate model the tree prices the floor with.
fn with_short_rate_model(mut loan: Bond) -> Bond {
    loan.instrument_pricing_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
            .with_hw1f_mean_reversion(0.03)
            .with_hw1f_sigma(0.01);
    loan.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    loan.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    loan
}

/// Construct a $1M 5-year 10% fixed loan with a 1.25× MOIC floor after year 2.
///
/// The floor is active from 2027-01-01 to maturity (2030-01-01), encoding a
/// standard 2-year no-call ("NC-2") private-credit structure. Any issuer
/// prepayment on or after 2027-01-01 must pay at least the floor-computed
/// redemption price, ensuring the investor earns at least 1.25× their invested
/// capital.
fn build_floored_loan() -> Bond {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let nc2_end = date!(2027 - 01 - 01);

    let mut loan = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.10).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("LOAN-FLOOR-001".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .expect("loan construction should succeed")
    .with_issue_price(finstack_quant_valuations_fixed_income::bond::IssuePrice::Par)
    .with_return_floor(
        ReturnFloorSpec::moic(
            1.25,
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::From(nc2_end)),
    );
    // Separately authorized contractual issuer call (VALUATIONS-BONDS-05 §1).
    loan.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: nc2_end,
            end: maturity,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    with_short_rate_model(loan)
}

// Test: construction is valid and produces a positive PV

#[test]
fn return_floor_loan_prices_successfully() {
    let as_of = date!(2025 - 01 - 01);
    let loan = build_floored_loan();
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.06, as_of))
        .expect("insert market curve");

    let pv = loan
        .value(&market, as_of)
        .expect("floored loan should price without error");

    println!(
        "[return_floor_example] PV = {:.2} {}",
        pv.amount(),
        pv.currency()
    );

    // A 10%-coupon loan discounted at 6% should price above par.
    assert!(
        pv.amount() > 1_000_000.0,
        "10% coupon / 6% discount rate → should price above par, got {:.2}",
        pv.amount()
    );
    assert_eq!(pv.currency(), Currency::USD);
}

// Test: return metrics are sane and internally consistent

#[test]
fn return_floor_metrics_are_sane() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = build_floored_loan();
    // XIRR measures a purchase at the quoted price: here, par.
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.06, as_of))
        .expect("insert market curve");

    // Request all four return metrics in a single call.
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Moic,
                MetricId::MoicToWorst,
                MetricId::Xirr,
                MetricId::XirrToWorst,
            ],
            PricingOptions::default(),
        )
        .expect("metrics computation should succeed");

    let moic = *result.get_measures().get(MetricId::Moic.as_str()).unwrap();
    let moic_tw = *result
        .get_measures()
        .get(MetricId::MoicToWorst.as_str())
        .unwrap();
    let xirr = *result.get_measures().get(MetricId::Xirr.as_str()).unwrap();
    let xirr_tw = *result
        .get_measures()
        .get(MetricId::XirrToWorst.as_str())
        .unwrap();

    // ── Print values so the test doubles as a readable example ────────────────
    println!("[return_floor_example] MOIC             = {moic:.4}x");
    println!("[return_floor_example] MOIC to worst    = {moic_tw:.4}x");
    println!(
        "[return_floor_example] XIRR             = {:.2}%",
        xirr * 100.0
    );
    println!(
        "[return_floor_example] XIRR to worst    = {:.2}%",
        xirr_tw * 100.0
    );

    // ── Sanity bounds ─────────────────────────────────────────────────────────

    // A 5-year 10% coupon bullet at par: 5 × 10% coupons + 100% notional = 150%
    // total inflow → MOIC = 150/100 = 1.50. Allow some variation from conventions.
    assert!(
        moic > 1.0 && moic < 2.0,
        "MOIC should be in (1.0, 2.0) for a 5y 10% par loan, got {moic:.4}"
    );

    // XIRR of a ~par 10% loan should be close to 10%.
    assert!(
        xirr > 0.08 && xirr < 0.12,
        "XIRR should be near 10% for a 5y 10% coupon bond, got {:.4}",
        xirr
    );

    // ── Floor call-protection semantics ──────────────────────────────────────
    //
    // MoicToWorst is the MINIMUM over ALL exit paths, including the unfloored
    // maturity path. For a bullet bond this equals MOIC (no calls to exercise).
    // With the return floor lowered into a call schedule, early-call paths are
    // floored but maturity is not. For a bullet bond with no contractual calls
    // the floor adds synthetically callable paths; the maturity path still
    // dominates as the "worst" when there are no natural call economics.
    assert!(
        moic_tw <= moic + 1e-9,
        "MoicToWorst ({moic_tw:.4}) must be ≤ Moic ({moic:.4})"
    );
    assert!(
        xirr_tw <= xirr + 1e-9,
        "XirrToWorst ({xirr_tw:.4}) must be ≤ Xirr ({xirr:.4})"
    );

    // Both metrics must be positive (investor is not in a loss position on a
    // par-issued 10% coupon loan).
    assert!(
        moic_tw > 0.0,
        "MoicToWorst must be positive, got {moic_tw:.4}"
    );
    assert!(
        xirr_tw > -1.0,
        "XirrToWorst must be > -100%, got {xirr_tw:.4}"
    );
}

// Test: the min_moic shortcut produces an equivalent spec

#[test]
fn min_moic_shortcut_equivalent_to_explicit_full_window_spec() {
    let as_of = date!(2025 - 01 - 01);
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.06, as_of))
        .expect("insert market curve");

    // Shortcut: .with_return_floor(finstack_quant_valuations_fixed_income::bond::ReturnFloorSpec::moic(1.25, finstack_quant_valuations_fixed_income::bond::IssuePrice::Par, finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full)) → ProtectionWindow::Full
    let mut loan_shortcut = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.10).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("LOAN-SHORTCUT".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap()
    .with_return_floor(
        finstack_quant_valuations_fixed_income::bond::ReturnFloorSpec::moic(
            1.25,
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        ),
    );
    let auth_call = CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: maturity,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    };
    loan_shortcut.call_put = Some(auth_call.clone());

    // Explicit: ReturnFloorSpec::moic(1.25, finstack_quant_valuations_fixed_income::bond::IssuePrice::Par, finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full) with Full window
    let mut loan_explicit = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.10).expect("valid rate fixture");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("LOAN-EXPLICIT".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap()
    .with_return_floor(ReturnFloorSpec::moic(
        1.25,
        finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
        finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
    ));
    loan_explicit.call_put = Some(auth_call);

    let pv_shortcut = with_short_rate_model(loan_shortcut)
        .value(&market, as_of)
        .unwrap();
    let pv_explicit = with_short_rate_model(loan_explicit)
        .value(&market, as_of)
        .unwrap();

    println!(
        "[return_floor_example] min_moic shortcut PV = {:.2}",
        pv_shortcut.amount()
    );
    println!(
        "[return_floor_example] explicit spec PV     = {:.2}",
        pv_explicit.amount()
    );

    assert!(
        (pv_shortcut.amount() - pv_explicit.amount()).abs() < 1e-6,
        "min_moic shortcut and explicit ReturnFloorSpec::moic should give identical PV"
    );
}
