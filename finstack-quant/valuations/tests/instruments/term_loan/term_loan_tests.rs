//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
    CommitmentStep, DrawEvent, OidEirSpec,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    self, DdtlSpec, OidPolicy, TermLoan,
};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::Pricer;

fn mc() -> MarketContext {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.97), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

#[test]
fn term_loan_fixed_with_draws_and_fees() {
    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2027, time::Month::January, 1).unwrap();

    let loan = TermLoan::builder()
        .id("TL-001".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .calendar_id_opt(None)
        .stub(finstack_quant_core::dates::StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(Some(
            finstack_quant_valuations::instruments::fixed_income::loan_terms::UpfrontFee::Amount(
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ))
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            availability_start: issue,
            availability_end: Date::from_calendar_date(2026, time::Month::January, 1).unwrap(),
            draws: vec![
                DrawEvent {
                    date: issue,
                    amount: Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"),
                },
                DrawEvent {
                    date: Date::from_calendar_date(2025, time::Month::July, 1).unwrap(),
                    amount: Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
                },
            ],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(10),
            commitment_fee_bp: rust_decimal_macros::dec!(25),
            fee_base: term_loan::CommitmentFeeBase::Undrawn,
            oid_policy: Some(OidPolicy::WithheldBp(rust_decimal_macros::dec!(100))), // 1% withheld OID on draws
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = mc();
    let pricer =
        finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanDiscountingPricer;
    let as_of = issue;

    // Ensure pricing runs and PV is finite
    let result = pricer.price_dyn(&loan, &market, as_of).expect("pricing ok");
    assert_eq!(result.instrument_id, "TL-001");
    assert!(result.value.amount().is_finite());

    // Build full schedule and verify flows exist and are ordered
    let sched = loan.cashflow_schedule(&market, as_of).unwrap();
    assert!(!sched.get_flows().is_empty());
    let mut last = sched.get_flows()[0].get_date();
    for cf in sched.get_flows() {
        assert!(cf.get_date() >= last);
        last = cf.get_date();
    }
}

#[test]
fn term_loan_commitment_fee_step_downs() {
    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let step_down = Date::from_calendar_date(2025, time::Month::July, 1).unwrap();
    let availability_end = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2027, time::Month::January, 1).unwrap();

    let loan = TermLoan::builder()
        .id("TL-STEPDOWN".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .calendar_id_opt(None)
        .stub(finstack_quant_core::dates::StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            availability_start: issue,
            availability_end,
            draws: vec![],
            commitment_steps: vec![CommitmentStep {
                date: step_down,
                amount: Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
                reduction_fee_bp: rust_decimal_macros::dec!(0),
            }],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(100),
            fee_base: term_loan::CommitmentFeeBase::Undrawn,
            oid_policy: None,
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let sched = loan.cashflow_schedule(&mc(), issue).unwrap();
    let fees: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::CommitmentFee)
        .collect();
    assert!(!fees.is_empty());

    let before = fees
        .iter()
        .filter(|cf| cf.get_date() < step_down)
        .map(|cf| cf.get_amount().amount())
        .next()
        .expect("fee before step-down");
    let after = fees
        .iter()
        .filter(|cf| cf.get_date() > step_down)
        .map(|cf| cf.get_amount().amount())
        .next()
        .expect("fee after step-down");

    // ACT/360 commitment fee at 100bp. First quarter on USD 10M (90
    // days), third quarter on USD 5M (92 days).
    assert!((before - 25_000.0).abs() < 1e-8);
    assert!((after - 12_777.777_777_777_777).abs() < 1e-8);

    let fee_at_step_down = fees
        .iter()
        .find(|cf| cf.get_date() == step_down)
        .expect("fee for interval ending on step-down date")
        .get_amount()
        .amount();
    let expected = 25_277.777_777_777_777;
    assert!(
        (fee_at_step_down - expected).abs() < 1e-8,
        "pre-step-down interval must use the old commitment: actual={fee_at_step_down}, expected={expected}"
    );
}

#[test]
fn term_loan_commitment_fee_windowed_to_availability() {
    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let availability_end = Date::from_calendar_date(2025, time::Month::July, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();

    let loan = TermLoan::builder()
        .id("TL-WINDOW".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(65, 3),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .calendar_id_opt(None)
        .stub(finstack_quant_core::dates::StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            availability_start: issue,
            availability_end,
            draws: vec![],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(50),
            fee_base: term_loan::CommitmentFeeBase::Undrawn,
            oid_policy: None,
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let sched = loan.cashflow_schedule(&mc(), issue).unwrap();
    let fee_dates: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::CommitmentFee)
        .map(|cf| cf.get_date())
        .collect();
    assert!(!fee_dates.is_empty());

    let max_fee_date = fee_dates.iter().max().copied().unwrap();
    assert!(
        max_fee_date <= availability_end,
        "fee after availability window: {} > {}",
        max_fee_date,
        availability_end
    );
}

#[test]
fn term_loan_oid_eir_amortization_schedule() {
    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2027, time::Month::January, 1).unwrap();

    let loan = TermLoan::builder()
        .id("TL-OID-EIR".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .calendar_id_opt(None)
        .stub(finstack_quant_core::dates::StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            availability_start: issue,
            availability_end: issue,
            draws: vec![DrawEvent {
                date: issue,
                amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            }],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(0),
            fee_base: term_loan::CommitmentFeeBase::Undrawn,
            oid_policy: Some(OidPolicy::WithheldBp(rust_decimal_macros::dec!(200))),
        }))
        .covenants_opt(None)
        .oid_eir_opt(Some(OidEirSpec::default()))
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = mc();
    let result = loan
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::EffectiveInterestAdjustment],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let eir = *result
        .get_measures()
        .get("oid_eir_rate")
        .expect("EIR rate should be reported");
    assert!(eir > 0.05);

    let total_amort = *result
        .get_measures()
        .get("effective_interest_adjustment")
        .expect("effective interest adjustment total should be reported");
    assert!(total_amort > 0.0);

    let has_series = result
        .get_measures()
        .keys()
        .any(|k| k.as_str().starts_with("effective_interest_adjustment::"));
    assert!(has_series);
}

#[test]
fn term_loan_pik_toggle_and_cash_sweep() {
    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();

    let cov = term_loan::TermLoanCovenantEvents {
        margin_steps: vec![],
        pik_toggles: vec![term_loan::PikToggle {
            date: Date::from_calendar_date(2025, time::Month::July, 1).unwrap(),
            enable_pik: true,
        }],
        cash_sweeps: vec![term_loan::CashSweepEvent {
            date: Date::from_calendar_date(2025, time::Month::October, 1).unwrap(),
            amount: Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
        }],
        draw_stop_dates: vec![],
        ..Default::default()
    };

    let loan = TermLoan::builder()
        .id("TL-PIK".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .calendar_id_opt(None)
        .stub(finstack_quant_core::dates::StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(Some(cov))
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = mc();
    let sched = loan.cashflow_schedule(&market, issue).unwrap();
    assert!(!sched.get_flows().is_empty());
    // Canonical schedules retain PIK classification for accrual and balance
    // replay, while dated settlement views exclude its non-cash amount.
    let has_pik = sched
        .get_flows()
        .iter()
        .any(|cf| cf.get_kind() == CFKind::Pik);
    assert!(has_pik);

    let cash_coupon_dates: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed)
        .map(|cf| cf.get_date())
        .collect();
    let toggle_date = Date::from_calendar_date(2025, time::Month::July, 1).unwrap();
    assert!(cash_coupon_dates.iter().any(|date| *date <= toggle_date));
    assert!(
        cash_coupon_dates.iter().all(|date| *date <= toggle_date),
        "cash interest must stop after PIK is enabled: {cash_coupon_dates:?}"
    );

    // The exported balances follow the capitalisation and the sweep.
    let envelope = finstack_quant_valuations::instruments::cashflow_export::instrument_cashflows(
        &loan,
        &market,
        &issue.to_string(),
        "discounting",
    )
    .unwrap();
    let sweep_date = Date::from_calendar_date(2025, time::Month::October, 1).unwrap();
    assert!(envelope.flows.iter().any(|row| row.date == sweep_date
        && row.principal_delta == Some(Money::from((-500_000_i64, Currency::USD)))));
    assert!(
        envelope
            .flows
            .iter()
            .filter(|row| row.kind == CFKind::Pik)
            .all(|row| row
                .principal_delta
                .is_some_and(|delta| delta.amount_decimal() > rust_decimal::Decimal::ZERO)
                && row.native_pv.is_none())
    );
    assert_eq!(
        envelope.flows.last().unwrap().closing_outstanding,
        Some(Money::zero(Currency::USD))
    );
}

#[test]
fn fixed_rate_margin_step_up_changes_coupon_from_effective_period() {
    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let step_date = Date::from_calendar_date(2025, time::Month::July, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();
    let covenants = term_loan::TermLoanCovenantEvents {
        margin_steps: vec![
            finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep {
                date: step_date,
                delta_bp: rust_decimal_macros::dec!(200),
            },
        ],
        ..Default::default()
    };
    let loan = TermLoan::builder()
        .id("TL-FIXED-STEP".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .calendar_id_opt(None)
        .stub(finstack_quant_core::dates::StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(Some(covenants))
        .attributes(Default::default())
        .build()
        .unwrap();

    let schedule = loan.cashflow_schedule(&mc(), issue).unwrap();
    let coupons: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Fixed)
        .map(|flow| (flow.get_date(), flow.get_rate().expect("fixed coupon rate")))
        .collect();
    assert!(
        coupons
            .iter()
            .any(|(date, rate)| { *date <= step_date && (*rate - 0.06).abs() < 1e-12 })
    );
    assert!(
        coupons
            .iter()
            .any(|(date, rate)| { *date > step_date && (*rate - 0.08).abs() < 1e-12 })
    );
}

#[test]
fn term_loan_pv_and_metrics_are_plausible() {
    use finstack_quant_core::dates::BusinessDayConvention;
    use finstack_quant_core::dates::StubKind;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2028, time::Month::January, 1).unwrap();

    // Simple fixed-rate bullet term loan for this test
    let loan = TermLoan::builder()
        .id("TL-BULLET".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        }) // 5%
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None) // Bullet
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .call_schedule_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = mc();
    let as_of = issue;

    // PV
    let pv = loan.value(&market, as_of).unwrap();
    // Expected PV for a 3-year 5% coupon bullet loan with discount factors [1.0, 0.97, 0.85]
    // This is a rough value; precise computation requires exact schedule and discounting
    assert!(
        pv.amount() > 900_000.0 && pv.amount() < 1_100_000.0,
        "PV sanity check: {}",
        pv.amount()
    );

    // Compute metrics (YTM and DV01)
    let metrics = vec![MetricId::Ytm, MetricId::Dv01];
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Verify YTM is computed and reasonable for a 5% fixed-rate loan
    let ytm = result
        .get_measures()
        .get("ytm")
        .expect("YTM should be computed");
    assert!(ytm > &0.03 && ytm < &0.10, "YTM sanity check: {}", ytm);

    // Verify DV01 is computed
    let dv01 = result
        .get_measures()
        .get("dv01")
        .expect("DV01 should be computed");
    assert!(
        dv01.is_finite() && dv01.abs() > 0.0,
        "DV01 should be non-zero: {}",
        dv01
    );

    // Signed canonical schedule includes all flows (coupons, redemption,
    // and initial negative notional disbursement).
    let all_flows = loan.get_settlements(&market, as_of, as_of, true).unwrap();
    let positive_count = all_flows.iter().filter(|(_, a)| a.amount() > 0.0).count();
    assert!(
        positive_count > 0,
        "Schedule should have positive coupon/redemption flows"
    );
}

#[test]
fn term_loan_amortizing_outstanding_path() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::dates::BusinessDayConvention;
    use finstack_quant_core::dates::StubKind;

    let issue = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2027, time::Month::January, 1).unwrap();

    // Amortizing loan with PercentOfRemainingPerPeriod
    let loan = TermLoan::builder()
        .id("TL-AMORT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(
            finstack_quant_cashflows::builder::AmortizationSpec::PercentOfRemainingPerPeriod {
                fraction: rust_decimal::Decimal::new(125, 3),
            },
        ) // 12.5% per quarter
        .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .call_schedule_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = mc();

    // Build holder-view schedule and verify it still exposes amortizing repayments.
    let sched = loan.cashflow_schedule(&market, issue).unwrap();
    let amortization_flows: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .collect();

    assert!(
        !amortization_flows.is_empty(),
        "Holder-view schedule should expose amortizing repayments"
    );
    // Signed canonical schedule preserves initial negative notional.
    // Verify that positive coupon/amortization flows exist alongside any
    // negative notional flows.
    let has_positive = sched
        .get_flows()
        .iter()
        .any(|cf| cf.get_amount().amount() > 0.0);
    assert!(
        has_positive,
        "Schedule should have positive coupon/amortization flows"
    );
}

// Retired wire keys: the TermLoan override channel and old step names.

fn envelope_with(example: &str, pointer: &str, key: &str, value: serde_json::Value) -> String {
    let mut json: serde_json::Value = serde_json::from_str(example).expect("example JSON");
    json.pointer_mut(pointer)
        .and_then(serde_json::Value::as_object_mut)
        .unwrap_or_else(|| panic!("example is missing object {pointer}"))
        .insert(key.to_string(), value);
    json.to_string()
}

fn assert_envelope_rejects(json: &str, key: &str) {
    let err = serde_json::from_str::<
        finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope,
    >(json)
    .expect_err("retired key must be rejected");
    assert!(err.to_string().contains(key), "{err}");
}

const TERM_LOAN_EXAMPLE: &str = include_str!("../json_examples/term_loan.json");
const REVOLVER_EXAMPLE: &str = include_str!("../json_examples/revolving_credit.json");

#[test]
// schema-rejection-test: instrument_pricing_overrides.term_loan
fn term_loan_rejects_retired_pricing_override_channel() {
    let json = envelope_with(
        TERM_LOAN_EXAMPLE,
        "/instrument/spec",
        "instrument_pricing_overrides",
        serde_json::json!({"term_loan": {"margin_add_bp_by_date": [["2025-07-01", 100]]}}),
    );
    assert_envelope_rejects(&json, "term_loan");
}

#[test]
// schema-rejection-test: covenants.margin_stepups (now margin_steps)
fn term_loan_rejects_retired_margin_stepups_key() {
    let json = envelope_with(
        TERM_LOAN_EXAMPLE,
        "/instrument/spec",
        "covenants",
        serde_json::json!({
            "margin_stepups": [{"date": "2025-07-01", "delta_bp": 100}],
            "pik_toggles": [],
            "cash_sweeps": [],
            "draw_stop_dates": []
        }),
    );
    assert_envelope_rejects(&json, "margin_stepups");
}

#[test]
// schema-rejection-test: ddtl.commitment_step_downs (now commitment_steps)
fn term_loan_rejects_retired_commitment_step_downs_key() {
    let json = envelope_with(
        TERM_LOAN_EXAMPLE,
        "/instrument/spec",
        "ddtl",
        serde_json::json!({
            "commitment": {"amount": "1000000", "currency": "USD"},
            "availability_start": "2025-01-01",
            "availability_end": "2026-01-01",
            "draws": [],
            "commitment_step_downs": [],
            "usage_fee_bp": "0",
            "commitment_fee_bp": "0",
            "fee_base": "undrawn",
            "oid_policy": null
        }),
    );
    assert_envelope_rejects(&json, "commitment_step_downs");
}

#[test]
// schema-rejection-test: RevolvingCredit.commitment_schedule (now commitment_steps)
fn revolving_credit_rejects_retired_commitment_schedule_key() {
    let json = envelope_with(
        REVOLVER_EXAMPLE,
        "/instrument/spec",
        "commitment_schedule",
        serde_json::json!([]),
    );
    assert_envelope_rejects(&json, "commitment_schedule");
}

#[test]
// schema-rejection-test
fn retired_oid_withheld_pct_and_separate_pct_keys_are_rejected() {
    for retired in [
        serde_json::json!({"withheld_pct": 200}),
        serde_json::json!({"separate_pct": 200}),
    ] {
        serde_json::from_value::<OidPolicy>(retired.clone())
            .expect_err(&format!("{retired} uses a retired key"));
    }
    let bp: OidPolicy =
        serde_json::from_value(serde_json::json!({"withheld_bp": "200"})).expect("withheld_bp");
    assert!(matches!(bp, OidPolicy::WithheldBp(v) if v == rust_decimal_macros::dec!(200)));
}
