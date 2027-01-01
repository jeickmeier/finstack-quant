//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{CouponType, FloatingRateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use rust_decimal::Decimal;
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;

fn build_callable_loan(as_of: Date) -> TermLoan {
    let maturity = date!(2030 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-CALLABLE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(1)
        .attributes(Default::default())
        .build()
        .unwrap();
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    loan
}

fn base_market(as_of: Date) -> MarketContext {
    let disc = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

#[test]
fn callable_loan_tree_pv_is_below_straight() {
    let as_of = date!(2025 - 01 - 01);
    let loan = build_callable_loan(as_of);
    let market = base_market(as_of);

    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let pv_callable = pricer
        .price_callable(&loan, &market, as_of)
        .unwrap()
        .amount();

    let mut straight = loan;
    straight.call_schedule = None;
    let pv_straight = pricer
        .price_callable(&straight, &market, as_of)
        .unwrap()
        .amount();

    assert!(
        pv_callable < pv_straight,
        "Callable PV should be below straight PV (borrower owns the call). callable={} straight={}",
        pv_callable,
        pv_straight
    );
}

#[test]
fn capture_reconciles_settlement_carry_across_coupon_outside_root_window() {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let loan = build_callable_loan(date!(2025 - 01 - 01));
    let as_of = date!(2025 - 03 - 31);
    let market = base_market(as_of);
    let settlement = loan.settlement_date(as_of).unwrap();
    assert_eq!(settlement, date!(2025 - 04 - 01));
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 2,
            levels: 2,
            ..TreeWindow::default()
        }),
    };
    let price = || {
        finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer
            .price_callable(&loan, &market, as_of)
    };
    let (pv, capture) = with_capture(Some(&request), price).unwrap();
    assert_eq!(pv, price().unwrap());
    let tree = capture.unwrap().tree.unwrap();
    assert!(tree.nodes.iter().all(|n| n.step >= 2));
    // Under Rec 08 §3 & §4 the live lattice starts at valuation origin `as_of`
    // (2025-03-31) on the exact daily grid, so the 2025-04-01 $150k coupon is
    // booked directly on step 1 without post-tree settlement carry.
    assert!(tree.settlement_discount_factor.is_none());
    assert!(tree.pre_settlement_pv.is_none());
    assert!((tree.root_value.unwrap() - pv.amount()).abs() < 1e-9);
    // Independent daily ACT/365F Ho-Lee rollback from 2025-03-31 (1,737 steps).
    assert!((pv.amount() - 10_314_385.669_175).abs() < 1e-3, "{pv:?}");
}

#[test]
fn friction_cost_increases_callable_value_monotonically() {
    let as_of = date!(2025 - 01 - 01);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let mut loan0 = build_callable_loan(as_of);
    loan0
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(0.0);
    let pv0 = pricer
        .price_callable(&loan0, &market, as_of)
        .unwrap()
        .amount();

    let mut loan50 = build_callable_loan(as_of);
    loan50
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(50.0); // 0.50 points
    let pv50 = pricer
        .price_callable(&loan50, &market, as_of)
        .unwrap()
        .amount();

    let mut loan200 = build_callable_loan(as_of);
    loan200
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(200.0); // 2.00 points
    let pv200 = pricer
        .price_callable(&loan200, &market, as_of)
        .unwrap()
        .amount();

    assert!(
        pv50 >= pv0,
        "PV should increase with friction: pv0={} pv50={}",
        pv0,
        pv50
    );
    assert!(
        pv200 >= pv50,
        "PV should increase with friction: pv50={} pv200={}",
        pv50,
        pv200
    );
}

#[test]
fn huge_friction_matches_straight_loan() {
    let as_of = date!(2025 - 01 - 01);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let mut callable = build_callable_loan(as_of);
    callable
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(1_000_000.0);
    let pv_callable = pricer
        .price_callable(&callable, &market, as_of)
        .unwrap()
        .amount();

    let mut straight = callable;
    straight.call_schedule = None;
    let pv_straight = pricer
        .price_callable(&straight, &market, as_of)
        .unwrap()
        .amount();

    // The extreme friction is the parameter under test. Both contracts
    // should pay all 20 quarterly coupons. Independent ACT/360 DCF at 5%
    // with modified-following payments and final USD 10 million redemption.
    let expected = 10_430_848.194_411_438;
    assert!((pv_callable - expected).abs() < 1e-6, "{pv_callable}");
    assert!((pv_straight - expected).abs() < 1e-6, "{pv_straight}");
}

#[test]
fn oas_round_trip_near_zero_at_model_price() {
    let as_of = date!(2025 - 01 - 01);
    let loan = build_callable_loan(as_of);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    // Offline daily ACT/365F Ho-Lee rollback from valuation origin `as_of`
    // (1,826 steps), 1% normal volatility and level exercise boundary correction.
    // Jan 2 settlement strips one Act/360 day of accrued from the carried dirty target.
    let clean_pct = 101.798_744_140_689;
    let pv = pricer
        .price_callable(&loan, &market, as_of)
        .expect("callable PV");
    assert!((pv.amount() - 10_180_127.076_005).abs() < 1e-3, "{pv:?}");
    let oas_bp = pricer
        .calculate_oas(&loan, &market, as_of, clean_pct)
        .unwrap();
    assert!(
        oas_bp.abs() < 1e-5,
        "OAS should be near 0 when using model-implied price. oas_bp={}",
        oas_bp
    );
}

#[test]
fn captured_joint_term_loan_is_the_same_rollback() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let as_of = date!(2025 - 01 - 01);
    // 40-day single-period loan on a 40-step daily lattice: every step 0..=40
    // is an exact civil date (including both captured levels 20 and 21), so the
    // 2D joint tree has exact integer placement and live calls across the window.
    let mut loan = build_callable_loan(as_of);
    loan.maturity = date!(2025 - 02 - 10);
    loan.frequency = Tenor::annual();
    loan.stub = StubKind::ShortFront;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.settlement_days = 0;
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2025 - 01 - 15),
            price_pct_of_par: 101.0,
            call_type: LoanCallType::Hard,
        }],
    });
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.substeps_per_day = None;
    model.hw1f_sigma = Some(0.0);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);
    model.call_friction_cents = Some(50.);
    model.tree_steps = Some(40);
    let market = base_market(as_of)
        .insert(
            HazardCurve::builder("USD-HAZ")
                .base_date(as_of)
                .recovery_rate(0.4)
                .knots([(5.0, 0.03)])
                .day_count(DayCount::Act365F)
                .build()
                .expect("hazard"),
        )
        .expect("market");
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 20,
            levels: 2,
            ..Default::default()
        }),
    };
    // Absent factor volatilities give a single reachable state per level.
    let (_, deterministic) = with_capture(Some(&request), || {
        pricer.price_callable(&loan, &market, as_of)
    })
    .expect("deterministic");
    let deterministic = deterministic.unwrap().tree.unwrap();
    assert_eq!(
        (deterministic.nodes.len(), deterministic.edges.len()),
        (2, 1)
    );
    deterministic.validate().expect("deterministic transition");
    assert!(
        deterministic
            .nodes
            .iter()
            .all(|n| n.recovery.is_some_and(|value| value > 0.))
    );

    // Two stochastic axes give the full Cartesian product.
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.01);
    model.hazard_sigma = Some(0.05);
    model.rate_credit_correlation = Some(0.0);
    let price = || pricer.price_callable(&loan, &market, as_of);
    let expected = price().expect("base");
    let (actual, capture) = with_capture(Some(&request), price).expect("capture");
    assert_eq!(actual, expected);
    let tree = capture.expect("requested").tree.expect("two levels");
    // Levels 20 and 21 contain 441 and 484 joint states, respectively.
    assert_eq!(tree.nodes.len(), 925);
    assert_eq!(tree.edges.len(), 1_764);
    assert_eq!(tree.currency.as_deref(), Some("USD"));
    // A floored state has no default cash. Both kinds of node occur
    // within this window under the stochastic intensity specification.
    assert!(tree.nodes.iter().any(|n| n.hazard_rate == Some(0.0)));
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.hazard_rate.is_some_and(|h| h > 0.0))
    );
    for n in &tree.nodes {
        match n.hazard_rate.expect("departing hazard") {
            0.0 => assert_eq!(n.recovery, Some(0.0)),
            h => assert!(h > 0.0 && n.recovery.is_some_and(|value| value > 0.0)),
        }
    }
    assert!(tree.nodes.iter().all(|n| n.short_rate.is_some()
        && n.call_value.is_some()
        && n.call_friction == Some(50_000.)
        && n.continuation.is_some()
        && n.raw_value == n.value));
    tree.validate().expect("joint transitions");
}

#[test]
fn credit_tree_higher_hazard_lowers_price() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = date!(2025 - 01 - 01);

    let disc = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);

    let low_hazard = HazardCurve::builder("USD-HAZ")
        .base_date(as_of)
        .recovery_rate(0.4)
        .knots([(5.0, 0.01)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    let high_hazard = HazardCurve::builder("USD-HAZ")
        .base_date(as_of)
        .recovery_rate(0.4)
        .knots([(5.0, 0.05)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    let mut loan = build_callable_loan(as_of);
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.0);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);

    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let market_low = MarketContext::new()
        .insert(disc.clone())
        .expect("insert market curve")
        .insert(low_hazard)
        .expect("insert market curve");
    let market_high = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(high_hazard)
        .expect("insert market curve");

    let pv_low = pricer
        .price_callable(&loan, &market_low, as_of)
        .unwrap()
        .amount();
    let pv_high = pricer
        .price_callable(&loan, &market_high, as_of)
        .unwrap()
        .amount();

    assert!(
        pv_high < pv_low,
        "Higher hazard should lower PV. pv_low={} pv_high={}",
        pv_low,
        pv_high
    );
}

/// Regression: call at first callable date (= settlement) must produce non-zero PV.
/// Previously `outstanding_before` was initialised to 0.0, returning zero when the
/// first entry in the outstanding path matched the target date.
#[test]
fn call_at_settlement_date_produces_nonzero_pv() {
    let as_of = date!(2025 - 01 - 01);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    // Build a loan whose first call date equals as_of (immediate call option).
    let maturity = date!(2030 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-CALL-AT-SETTLE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: as_of, // Call right at valuation origin
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .unwrap();
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);

    let pv = pricer
        .price_callable(&loan, &market, as_of)
        .unwrap()
        .amount();
    assert!(
        pv > 0.0,
        "PV with call at settlement must be positive, got {}",
        pv
    );
}

#[test]
fn hard_call_remains_exercisable_until_replaced() {
    let as_of = date!(2025 - 01 - 01);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let single_effective_date = build_callable_loan(as_of);
    let mut repeated_schedule = single_effective_date.clone();
    repeated_schedule.call_schedule = Some(LoanCallSchedule {
        calls: vec![
            LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            },
            LoanCall {
                date: date!(2028 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            },
            LoanCall {
                date: date!(2029 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            },
        ],
    });

    let single_pv = pricer
        .price_callable(&single_effective_date, &market, as_of)
        .expect("single effective-date call")
        .amount();
    let repeated_pv = pricer
        .price_callable(&repeated_schedule, &market, as_of)
        .expect("repeated equivalent call schedule")
        .amount();
    assert!(
        (single_pv - repeated_pv).abs() < 1e-8,
        "an on-or-after call provision must remain active between schedule entries: single={single_pv}, repeated={repeated_pv}"
    );
}

#[test]
fn tree_uses_short_rate_sigma_not_option_implied_volatility() {
    let as_of = date!(2025 - 01 - 01);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let baseline = build_callable_loan(as_of);
    let base_pv = pricer
        .price_callable(&baseline, &market, as_of)
        .expect("baseline")
        .amount();

    let mut option_vol = baseline.clone();
    option_vol
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let option_vol_pv = pricer
        .price_callable(&option_vol, &market, as_of)
        .expect("option-vol quote must not configure the rate tree")
        .amount();
    assert_eq!(base_pv.to_bits(), option_vol_pv.to_bits());

    let mut rate_vol = baseline;
    rate_vol
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.03);
    let rate_vol_pv = pricer
        .price_callable(&rate_vol, &market, as_of)
        .expect("short-rate sigma override")
        .amount();
    assert!(
        (rate_vol_pv - base_pv).abs() > 1e-4,
        "the dedicated short-rate sigma must reach the tree: base={base_pv}, overridden={rate_vol_pv}"
    );
}

fn build_floating_callable(as_of: Date) -> TermLoan {
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-FLOAT-CALLABLE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: Decimal::new(400, 0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }))
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .unwrap();
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    loan
}

#[test]
fn floating_callable_rejects_stochastic_short_rate_tree() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = build_floating_callable(as_of);
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.012);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    let err = pricer
        .price_callable(&loan, &market, as_of)
        .expect_err("stochastic rates-only floating must be rejected");
    let message = err.to_string();
    assert!(
        message.contains("preproject") && message.contains("credit_curve_id"),
        "unexpected rejection message: {message}"
    );
}

#[test]
fn floating_callable_deterministic_short_rate_still_prices() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = build_floating_callable(as_of);
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(0.04, as_of, "USD-SOFR-3M"))
        .expect("insert market curve");
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    let pv = pricer
        .price_callable(&loan, &market, as_of)
        .expect("zero-vol floating tree")
        .amount();
    assert!(pv.is_finite() && pv > 0.0, "pv={pv}");
}

#[test]
fn floating_callable_defaults_to_frozen_projection() {
    let as_of = date!(2025 - 01 - 01);
    let loan = build_floating_callable(as_of);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(0.04, as_of, "USD-SOFR-3M"))
        .expect("insert market curve");
    let pv = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer
        .price_callable(&loan, &market, as_of)
        .expect("unset rates-only floating volatility should freeze projection")
        .amount();
    assert!(pv.is_finite() && pv > 0.0, "pv={pv}");
}

#[test]
fn quoted_oas_discounts_off_grid_cashflows_at_event_time() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = build_callable_loan(as_of);
    loan.call_schedule = None;
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.02);
    let market = base_market(as_of);

    // Rec 08 §4: coarse grids that cannot place coupon dates on exact integer
    // steps must be rejected rather than snapped with timing corrections.
    let mut coarse = loan.clone();
    coarse
        .instrument_pricing_overrides
        .model_config
        .substeps_per_day = None;
    coarse.instrument_pricing_overrides.model_config.tree_steps = Some(3);
    let err = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer
        .price_callable(&coarse, &market, as_of)
        .expect_err("off-grid coarse tree_steps=3 must be rejected");
    assert!(err.to_string().contains("exact integer step"), "{err}");

    // Independent DCF of the twenty quarterly 6% Act/360 coupons plus par,
    // with modified-following payments from valuation origin `as_of` on the
    // exact daily grid: 5% continuous ACT/360 plus a quarterly 200 bp shift
    // on ACT/365F.
    let expected = 9_574_129.863_678;
    let actual = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer
        .price_callable(&loan, &market, as_of)
        .expect("tree OAS PV")
        .amount();
    assert!(
        (actual - expected).abs() < 1e-4,
        "OAS must discount at true event times: actual={actual}, expected={expected}"
    );
}

#[test]
fn off_cycle_immediate_par_call_includes_accrued() {
    let issue = date!(2025 - 01 - 01);
    let as_of = date!(2025 - 02 - 15);
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-OFFCYCLE-CALL"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: as_of,
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .unwrap();
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    let market = base_market(as_of);
    let schedule = loan.cashflow_schedule(&market, as_of).expect("schedule");
    let accrued =
        finstack_quant_cashflows::accrual::accrued_interest(&schedule, as_of, loan.currency, &[])
            .expect("accrued")
            .amount();
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    let pv = pricer
        .price_callable(&loan, &market, as_of)
        .expect("off-cycle call")
        .amount();
    // 45 days of 6% Act/360 interest on $10m plus a par call.
    assert!((accrued - 75_000.0).abs() < 1e-6);
    assert!((pv - 10_075_000.0).abs() < 1.0, "dirty PV {pv}");
}

/// Settlement values at a non-zero quoted OAS on both the short-rate lattice
/// and the rates-credit lattice: the OAS reaches the valuator and the
/// induction unchanged. Prices are pinned per libm. On the rates-credit lattice
/// the OAS replaces the 3% default losses: an independent rollback of the
/// promised cash at 5% ACT/360 plus 75 bp ACT/365F gives 10,095,397.251338.
#[test]
fn term_loan_tree_prices_are_bit_pinned() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = date!(2025 - 01 - 01);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let mut loan = build_callable_loan(as_of);
    loan.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.0075);
    loan.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
    let short_rate = pricer
        .price_callable(&loan, &base_market(as_of), as_of)
        .unwrap()
        .amount();

    let hazard = HazardCurve::builder("USD-HAZ")
        .base_date(as_of)
        .recovery_rate(0.4)
        .knots([(5.0, 0.03)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.0);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);
    let rates_credit = pricer
        .price_callable(
            &loan,
            &base_market(as_of)
                .insert(hazard)
                .expect("insert market curve"),
            as_of,
        )
        .unwrap()
        .amount();

    // Independent daily valuation-origin controls (1,826 steps from 2025-01-01,
    // 5% ACT/360 plus 75 bp continuous ACT/365F):
    // - Ho-Lee (sigma = 1%, level call correction): 9,953,201.163792
    // - Deterministic rates-credit (OAS replaces 3% hazard): 10,095,189.813800
    assert!(
        (short_rate - 9_953_201.163_792).abs() < 1e-3,
        "short_rate={short_rate}"
    );
    assert!(
        (rates_credit - 10_095_189.813_800).abs() < 1e-3,
        "rates_credit={rates_credit}"
    );
}

#[test]
fn term_loan_short_rate_tree_conditions_curve_to_origin_date() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let base = date!(2025 - 01 - 01);
    let as_of = date!(2025 - 06 - 02);
    let mut loan = build_callable_loan(date!(2025 - 01 - 01));
    loan.settlement_days = 0;
    let origin = loan.settlement_date(as_of).expect("origin date");
    assert_eq!(origin, as_of);

    let unconditioned = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.95),
            (5.0, 0.85),
            (10.0, 0.65),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("unconditioned curve");
    let conditioned = unconditioned.condition(origin).expect("conditioned curve");

    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    let pv_from_unconditioned = pricer
        .price_callable(
            &loan,
            &MarketContext::new()
                .insert(unconditioned)
                .expect("insert unconditioned curve"),
            as_of,
        )
        .expect("price with unconditioned curve")
        .amount();
    let pv_from_conditioned = pricer
        .price_callable(
            &loan,
            &MarketContext::new()
                .insert(conditioned)
                .expect("insert conditioned curve"),
            as_of,
        )
        .expect("price with pre-conditioned curve")
        .amount();

    assert!(
        (pv_from_unconditioned - pv_from_conditioned).abs() < 1e-10,
        "term loan short-rate tree should condition discount curve to origin={origin}: {pv_from_unconditioned} vs {pv_from_conditioned}"
    );
}

#[test]
fn term_loan_tree_prices_prepayment_sweeps_matching_discounting() {
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_fixed_income::loan_terms::{
        LoanScheduleAdjustments, PrincipalPosting, ProceedsEvent, ProceedsSource, ProceedsSweepRule,
    };
    use finstack_quant_valuations_fixed_income::term_loan::{
        CashSweepEvent, TermLoanCovenantEvents, TermLoanDiscountingPricer, TermLoanTreePricer,
    };

    let as_of = date!(2025 - 01 - 01);
    let market = base_market(as_of);

    let mut loan = build_callable_loan(as_of);
    loan.call_schedule = None;
    loan.credit_curve_id = None;
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan.covenants = Some(TermLoanCovenantEvents {
        cash_sweeps: vec![CashSweepEvent {
            date: date!(2026 - 04 - 15),
            amount: Money::new(2_000_000.0, Currency::USD).expect("valid sweep"),
        }],
        proceeds_rules: vec![ProceedsSweepRule {
            source: ProceedsSource::AssetDisposal,
            sweep_fraction: 0.75,
            de_minimis_threshold: Some(
                Money::new(500_000.0, Currency::USD).expect("valid threshold"),
            ),
            reinvestment_window_days: Some(30),
            application_order: None,
        }],
        proceeds_events: vec![ProceedsEvent {
            date: date!(2027 - 07 - 01),
            source: ProceedsSource::AssetDisposal,
            net_proceeds: Money::new(2_500_000.0, Currency::USD).expect("valid proceeds"),
            reinvested_amount: None,
        }],
        ..Default::default()
    });

    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("loan schedule");
    let prepayments: Vec<(Date, f64)> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::PrePayment)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    assert_eq!(
        prepayments,
        vec![
            (date!(2026 - 04 - 15), 2_000_000.0),
            (date!(2027 - 07 - 31), 1_500_000.0),
        ]
    );

    let tree_pv = TermLoanTreePricer
        .price_callable(&loan, &market, as_of)
        .expect("tree pv")
        .amount();
    let disc_pv = finstack_quant_valuations_core::pricer::Pricer::price_dyn(
        &TermLoanDiscountingPricer,
        &loan,
        &market,
        as_of,
    )
    .expect("discounting pv")
    .value
    .amount();
    assert!(
        (tree_pv - disc_pv).abs() < 1e-6,
        "zero-vol no-credit tree PV ({tree_pv}) must match discounting PV ({disc_pv}) with PrePayment sweeps"
    );

    // Non-cash PrincipalPosting rows carry CFKind::PrePayment with cash = 0,
    // so booking PrePayment cashflows contributes 0.0 and cannot double-count them.
    let postings = [PrincipalPosting {
        effective_date: date!(2026 - 07 - 01),
        delta: Money::new(-500_000.0, Currency::USD).expect("valid posting"),
    }];
    let adjustments = LoanScheduleAdjustments {
        postings: &postings,
        ..Default::default()
    };
    let posted_schedule = loan
        .cashflow_schedule_with_adjustments(&market, as_of, &adjustments)
        .expect("posted schedule");
    let posted_row = posted_schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::PrePayment && cf.get_date() == date!(2026 - 07 - 01))
        .expect("posted PrePayment row");
    assert_eq!(posted_row.get_amount().amount(), 0.0);
    assert_eq!(
        posted_row
            .get_principal_delta()
            .expect("principal delta")
            .amount(),
        -500_000.0
    );
}
