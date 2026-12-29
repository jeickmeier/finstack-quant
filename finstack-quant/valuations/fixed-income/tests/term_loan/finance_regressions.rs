//! Loan cashflow and call-exercise regressions from the finance review.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, OvernightIndexConstraintApplication, RateSpec,
};
use finstack_quant_cashflows::builder::{FloatingLegCompounding, FloatingRateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::bond::MakeWholeSpec;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use rust_decimal::Decimal;
use time::Duration;
use time::macros::date;

fn base_loan() -> TermLoan {
    let mut loan = TermLoan::example().expect("loan");
    loan.notional_limit = Money::new(1_000_000.0, Currency::USD).expect("notional");
    loan.issue_date = date!(2025 - 01 - 01);
    loan.maturity = date!(2026 - 01 - 01);
    loan.settlement_days = 0;
    loan.frequency = Tenor::semi_annual();
    loan.day_count = DayCount::Thirty360;
    // 30/360 accrual has no exact annual-effective quote basis; yields are
    // quoted on ACT/365F (resolution O11).
    loan.yield_basis = finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = Some("weekends_only".into());
    loan.stub = StubKind::None;
    loan.ddtl = None;
    loan.covenants = None;
    loan.upfront_fee = None;
    loan.amortization = AmortizationSpec::None;
    loan.call_schedule = None;
    loan.credit_curve_id = None;
    loan.discount_curve_id = "D".into();
    loan.rate = RateSpec::Fixed { rate: 0.1 };
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan
}

fn discount_market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("D")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
}

fn overnight_loan(mode: FloatingLegCompounding) -> (TermLoan, MarketContext, Date) {
    let mut loan = base_loan();
    loan.maturity = date!(2025 - 04 - 01);
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act360;
    let mut spec = FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: "USD-SOFR".into(),
        spread_bp: 0.into(),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::default(),
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    };
    spec.index_id = "TEST-ON".into();
    spec.forward_curve_id = "TEST-ON".into();
    spec.reset_frequency = Tenor::quarterly();
    spec.compounding = Some(mode);
    spec.fixing_calendar_id = Some("weekends_only".into());
    loan.rate = RateSpec::Floating(spec);
    let as_of = date!(2025 - 01 - 15);
    let daily_cont = 0.099_986_113_682_607_47;
    let forward =
        ForwardCurve::flat("TEST-ON", as_of, daily_cont, DayCount::Act360).expect("forward");
    // Include the lookback before issue; only the first accrual observation is low.
    let observations = (-7..14)
        .map(|day| {
            let d = loan.issue_date + Duration::days(day);
            (d, if day == 0 { 0.01 } else { 0.1 })
        })
        .collect();
    let history = ScalarTimeSeries::new(
        "FIXING:TEST-ON",
        observations,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("history");
    (
        loan,
        discount_market(as_of)
            .insert(forward)
            .expect("insert market curve")
            .insert_series(history),
        as_of,
    )
}

#[test]
fn seasoned_overnight_coupon_retains_observation_aggregation() {
    // Offline business-day replay over 90 Act/360 days. Jan 1 fixes
    // at 1%, the rest at 10%; projected weekend intervals include
    // compound growth. USD tolerances permit summation roundoff.
    for (mode, coupon, expected) in [
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            25_054.830_148_718_3,
            1_025_054.830_148_718_3,
        ),
        (
            FloatingLegCompounding::SimpleAverage,
            24_752.546_532_064_3,
            1_024_752.546_532_064_3,
        ),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
            24_540.927_248_019_7,
            1_024_540.927_248_019_7,
        ),
        (
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
            25_054.593_043_180_1,
            1_025_054.593_043_180_1,
        ),
    ] {
        let (loan, market, as_of) = overnight_loan(mode);
        let schedule = loan.cashflow_schedule(&market, as_of).expect("schedule");
        let row = schedule
            .get_flows()
            .iter()
            .find(|f| f.get_kind().is_coupon())
            .expect("coupon");
        assert!(
            (row.get_amount().amount() - coupon).abs() < 1e-6,
            "{mode:?} coupon {}",
            row.get_amount().amount()
        );
        let pv = loan.value(&market, as_of).expect("value").amount();
        assert!((pv - expected).abs() < 1e-6, "{mode:?}: {pv} != {expected}");
        assert!(
            pv > 1_024_000.0,
            "single low fixing must not replace the period: {pv}"
        );
    }
}

#[test]
fn seasoned_compounded_coupon_matches_daily_product_and_tree() {
    let (mut loan, market, as_of) =
        overnight_loan(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 });
    // Same zero-lookback replay as the cashflow test above.
    let expected = 1_025_054.830_148_718_3;
    assert!((loan.value(&market, as_of).expect("value").amount() - expected).abs() < 1e-6);
    // An out-of-the-money call routes the same overnight schedule through the tree.
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2025 - 02 - 01),
            price_pct_of_par: 200.0,
            call_type: LoanCallType::Hard,
        }],
    });
    assert!((loan.value(&market, as_of).expect("tree").amount() - expected).abs() < 1e-4);
}

#[test]
fn seasoned_term_reset_still_uses_the_single_contractual_fixing() {
    let (loan, market, as_of) = overnight_loan(FloatingLegCompounding::Simple);
    let pv = loan.value(&market, as_of).expect("term value").amount();
    assert!((pv - 1_002_500.0).abs() < 1e-6, "{pv}");
}

#[test]
fn seasoned_overnight_preserves_an_intraperiod_balance_change() {
    use finstack_quant_valuations_fixed_income::term_loan::{
        CashSweepEvent, TermLoanCovenantEvents,
    };
    let (mut loan, market, as_of) =
        overnight_loan(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 });
    loan.covenants = Some(TermLoanCovenantEvents {
        cash_sweeps: vec![CashSweepEvent {
            date: date!(2025 - 02 - 14),
            amount: Money::new(400_000.0, Currency::USD).expect("sweep"),
        }],
        ..Default::default()
    });
    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("segmented schedule");
    // The Feb 14 sweep reduces the outstanding balance to $600k after
    // 44 days. Continue the same overnight accumulation on the new balance.
    let sweep = schedule
        .get_flows()
        .iter()
        .find(|f| f.get_date() == date!(2025 - 02 - 14) && f.get_amount().amount() == 400_000.0);
    assert!(sweep.is_some());
    let expected = 1_019_849.709_663_884_6;
    let value = loan
        .value(&market, as_of)
        .expect("segmented value")
        .amount();
    assert!((value - expected).abs() < 1e-6, "{value} != {expected}");
    assert!(value > 1_019_000.0 && value < 1_021_000.0, "{value}");
}

fn make_whole_loan(spread_bp: f64) -> TermLoan {
    let mut loan = base_loan();
    // Daily steps place the first exercise and the coupon on July 1.
    loan.instrument_pricing_overrides.model_config.tree_steps = Some(365);
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2025 - 07 - 01),
            price_pct_of_par: 100.0,
            call_type: LoanCallType::MakeWhole(MakeWholeSpec {
                reference_curve_id: "REF".into(),
                spread_bp,
            }),
        }],
    });
    loan
}

fn make_whole_market(as_of: Date, ten_year_discount: f64) -> MarketContext {
    discount_market(as_of)
        .insert(
            DiscountCurve::builder("REF")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, ten_year_discount)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("reference"),
        )
        .expect("insert market curve")
}

#[test]
fn make_whole_calls_obey_first_exercise_bound_at_market_and_stress_spreads() {
    // First $50k coupon and the $1.05m final claim discounted over
    // 184 Act/365F days at the quoted spread. Values are USD.
    for (spread, bound) in [
        (25.0, 1_098_677.545_831_088_4),
        (500.0, 1_073_865.002_793_802_2),
    ] {
        let loan = make_whole_loan(spread);
        assert_eq!(loan.default_model(), ModelKey::Tree);
        let market = make_whole_market(loan.issue_date, 1.0);
        let pv = loan
            .value(&market, loan.issue_date)
            .expect("callable value")
            .amount();
        assert!(
            pv <= bound + 1e-5,
            "{spread}bp: {pv} > first-call bound {bound}"
        );
        assert!(pv < 1_099_000.0, "make-whole option was stripped: {pv}");
    }
}

#[test]
fn make_whole_zero_spread_and_floor_binding_controls() {
    let loan = make_whole_loan(0.0);
    let flat = make_whole_market(loan.issue_date, 1.0);
    assert!(
        (loan
            .value(&flat, loan.issue_date)
            .expect("zero spread")
            .amount()
            - 1_100_000.0)
            .abs()
            < 1e-5
    );
    // 50% continuously compounded over ten years.
    let high_reference = make_whole_market(loan.issue_date, 0.006_737_946_999_085_467);
    assert!(
        (loan
            .value(&high_reference, loan.issue_date)
            .expect("floor")
            .amount()
            - 1_050_000.0)
            .abs()
            < 1e-5
    );
}

#[test]
fn stochastic_rate_make_whole_is_explicitly_unsupported() {
    let mut loan = make_whole_loan(25.0);
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    let error = loan
        .value(&make_whole_market(loan.issue_date, 1.0), loan.issue_date)
        .expect_err("unsupported");
    assert!(
        error.to_string().contains("exercise-date reference curve"),
        "{error}"
    );
}

#[test]
fn make_whole_yields_use_reference_redemption() {
    let mut loan = make_whole_loan(25.0);
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let value = loan
        .price_with_metrics(
            &make_whole_market(loan.issue_date, 1.0),
            loan.issue_date,
            &[MetricId::Ytc, MetricId::Ytw],
            PricingOptions::default(),
        )
        .expect("yield metrics");
    // Annual-effective yield on $1,098,677.545831 received in 181
    // Act/365F days against the $1m clean purchase.
    let expected = 0.208_976_627_353_539_17;
    assert!(
        (value.get_measures()["ytc"] - expected).abs() < 1e-8,
        "{:?}",
        value.get_measures()
    );
    assert!(value.get_measures()["ytw"] <= value.get_measures()["ytc"]);
}

#[test]
fn mid_coupon_make_whole_yield_includes_accrued_exactly_once() {
    let mut loan = make_whole_loan(25.0);
    let call = &mut loan.call_schedule.as_mut().expect("calls").calls[0];
    call.date = date!(2025 - 04 - 01);
    call.price_pct_of_par = 120.0; // clean floor binds against the reference PV.
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let value = loan
        .price_with_metrics(
            &make_whole_market(loan.issue_date, 1.0),
            loan.issue_date,
            &[MetricId::Ytc],
            PricingOptions::default(),
        )
        .expect("mid-coupon yield");
    // ACT/365F quote over the 90 actual days from issue to the call date.
    // $1.225m dirty redemption against the $1m purchase.
    let expected = 1.277_407_802_216_197_2;
    assert!(
        (value.get_measures()["ytc"] - expected).abs() < 1e-8,
        "{:?}",
        value.get_measures()
    );
}

#[test]
fn replaced_make_whole_does_not_reject_a_live_hard_call() {
    let mut loan = make_whole_loan(25.0);
    loan.call_schedule
        .as_mut()
        .expect("calls")
        .calls
        .push(LoanCall {
            date: date!(2025 - 10 - 01),
            price_pct_of_par: 100.0,
            call_type: LoanCallType::Hard,
        });
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    let as_of = date!(2025 - 10 - 01);
    assert!(loan.value(&make_whole_market(as_of, 1.0), as_of).is_ok());
}
