//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{CouponType, FloatingRateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use rust_decimal::Decimal;
use time::macros::date;

use finstack_quant_valuations_test_support::test_helpers::{
    flat_discount_curve, flat_forward_curve,
};

fn build_callable_loan(as_of: Date) -> TermLoan {
    let maturity = date!(2030 - 01 - 01);
    TermLoan::builder()
        .id(InstrumentId::new("TL-CALLABLE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed { rate: 0.06 })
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
        .unwrap()
}

fn base_market(as_of: Date) -> MarketContext {
    let disc = flat_discount_curve(0.05, as_of, "USD-OIS");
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
    let mut loan = build_callable_loan(date!(2025 - 01 - 01));
    loan.instrument_pricing_overrides.model_config.tree_steps = Some(40);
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
    let df = tree.settlement_discount_factor.unwrap();
    let prior = tree.pre_settlement_pv.unwrap();
    let curve = market.get_discount("USD-OIS").unwrap();
    assert_eq!(df, curve.df_between_dates(as_of, settlement).unwrap());
    let coupon = 10_000_000. * 0.06 * 90. / 360.;
    assert!((prior - df * coupon).abs() < 1e-6);
    assert!((pv.amount() - (tree.root_value.unwrap() * df + prior)).abs() < 1e-6);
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

    assert!(
        (pv_callable - pv_straight).abs() / pv_straight.max(1.0) < 5e-6,
        "With huge friction, callable PV should match straight. callable={:.2} straight={:.2}",
        pv_callable,
        pv_straight
    );
}

#[test]
fn oas_round_trip_near_zero_at_model_price() {
    let as_of = date!(2025 - 01 - 01);
    let loan = build_callable_loan(as_of);
    let market = base_market(as_of);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let settlement = loan.settlement_date(as_of).expect("settlement");
    // The PV is anchored at `as_of`; the quote is a settlement-date price, so
    // carry the PV forward over the (flow-free) settlement lag.
    let df_settlement = market
        .get_discount("USD-OIS")
        .expect("discount curve")
        .df_between_dates(as_of, settlement)
        .expect("df");
    let pv = pricer
        .price_callable(&loan, &market, as_of)
        .unwrap()
        .amount()
        / df_settlement;
    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("cashflow schedule");
    let outstanding = schedule
        .outstanding_by_date()
        .expect("outstanding path")
        .into_iter()
        .rfind(|(date, _)| *date < settlement)
        .map_or(loan.notional_limit.amount(), |(_, amount)| amount.amount());
    let accrued = finstack_quant_cashflows::accrual::accrued_interest_amount(
        &schedule,
        settlement,
        &loan.accrual_config(),
    )
    .expect("accrued interest")
    .amount();
    let clean_pct = (pv - accrued) / outstanding * 100.0;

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
    let mut loan = build_callable_loan(as_of);
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    loan.instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(50.);
    loan.instrument_pricing_overrides.model_config.tree_steps = Some(40);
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
    let price = || pricer.price_callable(&loan, &market, as_of);
    let expected = price().expect("base");
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 20,
            levels: 2,
            ..Default::default()
        }),
    };
    let (actual, capture) = with_capture(Some(&request), price).expect("capture");
    assert_eq!(actual, expected);
    let tree = capture.expect("requested").tree.expect("two levels");
    assert_eq!(tree.nodes.len(), 21 * 21 + 22 * 22);
    assert_eq!(tree.edges.len(), 4 * 21 * 21);
    assert_eq!(tree.currency.as_deref(), Some("USD"));
    assert!(tree.nodes.iter().all(|n| n.short_rate.is_some()
        && n.hazard_rate.is_some()
        && n.call_value.is_some()
        && n.call_friction == Some(50_000.)
        && n.recovery.is_some_and(|value| value > 0.)
        && n.continuation.is_some()
        && n.raw_value == n.value));
    tree.validate().expect("joint transitions");
}

#[test]
fn credit_tree_higher_hazard_lowers_price() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = date!(2025 - 01 - 01);

    let disc = flat_discount_curve(0.05, as_of, "USD-OIS");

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
    let loan = TermLoan::builder()
        .id(InstrumentId::new("TL-CALL-AT-SETTLE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed { rate: 0.06 })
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
                date: as_of, // Call right at settlement
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .unwrap();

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
    TermLoan::builder()
        .id(InstrumentId::new("TL-FLOAT-CALLABLE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: Decimal::new(400, 0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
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
        .unwrap()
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
        .insert(flat_discount_curve(0.05, as_of, "USD-OIS"))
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
        .insert(flat_discount_curve(0.05, as_of, "USD-OIS"))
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
    use finstack_quant_core::cashflow::CFKind;

    let as_of = date!(2025 - 01 - 01);
    let mut loan = build_callable_loan(as_of);
    loan.call_schedule = None;
    loan.instrument_pricing_overrides.model_config.tree_steps = Some(3);
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.02);
    let market = base_market(as_of);
    let settlement = loan.settlement_date(as_of).expect("settlement");
    let discount = market.get_discount("USD-OIS").expect("discount curve");
    let schedule = loan.cashflow_schedule(&market, as_of).expect("schedule");
    let expected = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_date() > settlement && flow.get_kind() != CFKind::Pik)
        .try_fold(0.0, |pv, flow| {
            let t = discount.day_count().year_fraction(
                settlement,
                flow.get_date(),
                finstack_quant_core::dates::DayCountContext::default(),
            )?;
            let df = discount.df_between_dates(settlement, flow.get_date())?;
            Ok::<_, finstack_quant_core::Error>(pv + flow.get_amount().amount() * df * (-0.02 * t).exp())
        })
        .expect("analytical OAS PV")
        // PV on `as_of`: the settlement-date value discounted over the lag.
        * discount
            .df_between_dates(as_of, settlement)
            .expect("settlement df");
    let actual = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer
        .price_callable(&loan, &market, as_of)
        .expect("tree OAS PV")
        .amount();
    assert!(
        (actual - expected).abs() < 1.0,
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
        .rate(RateSpec::Fixed { rate: 0.06 })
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
    let market = base_market(as_of);
    let schedule = loan.cashflow_schedule(&market, as_of).expect("schedule");
    let accrued = finstack_quant_cashflows::accrual::accrued_interest_amount(
        &schedule,
        as_of,
        &loan.accrual_config(),
    )
    .expect("accrued")
    .amount();
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    let pv = pricer
        .price_callable(&loan, &market, as_of)
        .expect("off-cycle call")
        .amount();
    assert!(
        accrued > 1.0,
        "fixture must sit inside a coupon period, accrued={accrued}"
    );
    assert!(
        (pv - (10_000_000.0 + accrued)).abs() < 1.0,
        "immediate in-the-money par call must settle dirty: pv={pv}, dirty={}",
        10_000_000.0 + accrued
    );
}

/// Settlement values at a non-zero quoted OAS on both the short-rate lattice
/// and the rates-credit lattice: the OAS reaches the valuator and the
/// induction unchanged. Prices are pinned per libm.
#[test]
fn term_loan_tree_prices_are_bit_pinned() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = date!(2025 - 01 - 01);
    let pricer = finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let mut loan = build_callable_loan(as_of);
    loan.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.0075);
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

    let got = [short_rate.to_bits(), rates_credit.to_bits()];
    // Single-step non-smearing placement pinned across macOS and Linux libm (<= 32 ULPs tolerance).
    // The short-rate value includes the level-wide call correction.
    const PINNED: [u64; 2] = [4_711_601_901_462_419_541, 4_711_280_112_189_332_247];
    assert!(
        got[0].abs_diff(PINNED[0]) <= 32 && got[1].abs_diff(PINNED[1]) <= 32,
        "term loan tree prices moved off the pinned single-step baseline: short_rate={short_rate} rates_credit={rates_credit} bits={got:?}"
    );
}
