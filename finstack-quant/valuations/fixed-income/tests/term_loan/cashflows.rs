//! Term loan cashflow generation tests.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_cashflows::{CashflowProvider, CashflowScheduleSource};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations_fixed_income::term_loan::{
    CommitmentFeeBase, DdtlSpec, OidPolicy, TermLoan,
};
use time::macros::date;

fn build_market_context() -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 01))
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

#[test]
fn test_fixed_coupon_cashflows() {
    // Arrange
    let loan = TermLoan::builder()
        .id("TL-CF-FIXED".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2026 - 01 - 01)) // 1 year
        .rate(RateSpec::Fixed {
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
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    // Act
    let market = build_market_context();
    let as_of = date!(2025 - 01 - 01);
    let cashflows = loan.get_settlements(&market, as_of, as_of, true).unwrap();

    // USD 10m bullet. The four ACT/360 quarters have 90, 91, 92 and 92 days.
    let expected = [
        (date!(2025 - 01 - 01), -10_000_000.0),
        (date!(2025 - 04 - 01), 125_000.0),
        (date!(2025 - 07 - 01), 126_388.888_888_889),
        (date!(2025 - 10 - 01), 127_777.777_777_778),
        (date!(2026 - 01 - 01), 127_777.777_777_778),
        (date!(2026 - 01 - 01), 10_000_000.0),
    ];
    assert_eq!(cashflows.len(), expected.len());
    for ((paid, cash), (date, amount)) in cashflows.iter().zip(expected) {
        assert_eq!(*paid, date);
        assert_eq!(cash.currency(), Currency::USD);
        assert!((cash.amount() - amount).abs() < 1e-6, "{date}: {cash:?}");
    }
}

#[test]
fn test_pik_interest_capitalization() {
    // Arrange
    let loan = TermLoan::builder()
        .id("TL-CF-PIK".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Pik)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    // Act
    let market = build_market_context();
    let as_of = date!(2025 - 01 - 01);
    let cashflows = loan.get_settlements(&market, as_of, as_of, true).unwrap();

    // Offline decimal compounding of ten semiannual ACT/360 periods at 8%.
    // Only funding and the capitalized redemption settle in cash.
    assert_eq!(cashflows.len(), 2);
    assert_eq!(
        cashflows[0],
        (
            date!(2025 - 01 - 01),
            Money::from((-10_000_000_i64, Currency::USD))
        )
    );
    assert_eq!(cashflows[1].0, date!(2030 - 01 - 01));
    assert_eq!(cashflows[1].1.currency(), Currency::USD);
    assert!((cashflows[1].1.amount() - 14_884_877.612_778_883).abs() < 1e-6);
}

#[test]
fn sculpted_pik_terms_replay_cash_and_principal_after_serialization() {
    use finstack_quant_cashflows::builder::ScheduleParams;
    use finstack_quant_cashflows::sculpting::{
        CfadsAlignment, SculptingConstraints, SculptingRequest, TargetDscrSpec, sculpt_debt,
    };
    use finstack_quant_core::math::Compounding;
    use finstack_quant_valuations_core::metrics::returns::YieldBasis;

    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let request = SculptingRequest {
        issue_date: date!(2025 - 01 - 01),
        maturity: date!(2029 - 01 - 01),
        currency: Currency::USD,
        cfads: vec![
            (date!(2026 - 01 - 01), usd(20)),
            (date!(2027 - 01 - 01), usd(200)),
            (date!(2028 - 01 - 01), usd(200)),
            (date!(2029 - 01 - 01), usd(200)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(7, 2),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::annual(),
            business_day_convention: BusinessDayConvention::Unadjusted,
            stub: StubKind::None,
            day_count: DayCount::Thirty360,
            calendar_id: Some("weekends_only".into()),
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
        periodic_fee_bp: rust_decimal::Decimal::ZERO,
        constraints: SculptingConstraints {
            non_negative_principal: false,
            ..Default::default()
        },
        as_of: None,
    };
    let result = sculpt_debt(&request, None).expect("sculpt a capitalizing loan");
    let loan = TermLoan::builder()
        .id("TL-SCULPTED-PIK".into())
        .currency(request.currency)
        .notional_limit(result.sized_principal)
        .issue_date(request.issue_date)
        .maturity(request.maturity)
        .rate(request.rate)
        .frequency(request.schedule.get_frequency())
        .quote_compounding(Compounding::Periodic(std::num::NonZeroU32::MIN))
        .day_count(request.schedule.get_day_count())
        .yield_basis(YieldBasis::Act365F)
        .business_day_convention(request.schedule.get_business_day_convention())
        .stub(request.schedule.get_stub())
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(result.amortization)
        .attributes(Default::default())
        .build()
        .expect("PIK funds repayments above initial principal");

    let serialized = serde_json::to_vec(&loan).expect("serialize loan terms");
    let restored: TermLoan = serde_json::from_slice(&serialized).expect("restore loan terms");
    let replay = restored
        .cashflow_schedule(&MarketContext::new(), request.issue_date)
        .expect("rebuild from signed installments");
    assert_eq!(
        replay
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        result
            .schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap()
    );
    // Independent annual debt-service strip for 1.30 DSCR and 7% coupons.
    // The first payment covers only part of the cash interest.
    assert!((result.sized_principal.amount() - 391.706_117_097_973).abs() < 1e-9);
    let dates = [
        date!(2026 - 01 - 01),
        date!(2027 - 01 - 01),
        date!(2028 - 01 - 01),
        date!(2029 - 01 - 01),
    ];
    let expected = [
        403.740_929_910_215,
        278.156_641_157_777,
        143.781_452_192_667,
        0.0,
    ];
    let balances = replay.outstanding_at_dates(&dates).unwrap();
    assert_eq!(result.periods.len(), dates.len());
    assert_eq!(balances.len(), dates.len());
    for ((date, amount), (balance, period)) in dates
        .into_iter()
        .zip(expected)
        .zip(balances.iter().zip(&result.periods))
    {
        assert_eq!(period.accrual_end, date);
        assert_eq!(*balance, period.closing_balance);
        assert!(
            (balance.amount() - amount).abs() < 1e-9,
            "{date}: {balance:?}"
        );
    }
}

/// Regression: a fixed-amount OID (`WithheldAmount`) applies ONCE per
/// facility, pro-rated across draws by draw size. Previously the full amount
/// was withheld from EVERY draw, over-withholding N× the contractual OID on a
/// multi-draw DDTL.
#[test]
fn test_fixed_amount_oid_prorated_across_draws() {
    let issue = date!(2025 - 01 - 01);
    let draw_1_date = date!(2025 - 02 - 15);
    let draw_2_date = date!(2025 - 05 - 15);
    let oid = 300_000.0;

    let ddtl = DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: issue,
        availability_end: date!(2025 - 12 - 31),
        draws: vec![
            DrawEvent {
                date: draw_1_date,
                amount: Money::new(6_000_000.0, Currency::USD).expect("valid money fixture"),
            },
            DrawEvent {
                date: draw_2_date,
                amount: Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
            },
        ],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(OidPolicy::WithheldAmount(
            Money::new(oid, Currency::USD).expect("valid money fixture"),
        )),
    };

    let loan = TermLoan::builder()
        .id("TL-CF-OID-PRORATA".into())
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
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(ddtl))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let flows = loan.get_settlements(&market, issue, issue, true).unwrap();

    // Draw dates fall mid-quarter, so the only flows on those dates are the
    // funding legs. Pro-rata OID: 300k × 6/10 = 180k, 300k × 4/10 = 120k.
    for (date, expected) in [(draw_1_date, -5_820_000.0), (draw_2_date, -3_880_000.0)] {
        let mut payments = flows.iter().filter(|(d, _)| *d == date);
        let funding = payments.next().expect("draw funding").1.amount();
        assert!(payments.next().is_none(), "duplicate funding on {date}");
        assert!(
            (funding - expected).abs() < 5e-7,
            "funding on {date} = {funding}"
        );
    }
}

/// Each quarterly principal payment halves the remaining balance.
#[test]
fn test_over_amortization_is_capped() {
    let loan = TermLoan::builder()
        .id("TL-CF-OVERCAP".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2026 - 01 - 01)) // 1 year, 4 quarterly periods
        .rate(RateSpec::Fixed {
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
        .amortization(AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::new(5, 1),
        })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let as_of = date!(2025 - 01 - 01);

    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("cashflow schedule should succeed even with excessive amort");

    // Hand schedule for a 50% quarterly paydown of remaining principal.
    let amounts = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount())
        .collect::<Vec<_>>();
    assert_eq!(amounts, [500_000.0, 250_000.0, 125_000.0, 62_500.0]);
}

/// Linear amortization with start == issue should NOT generate an amort event at origination.
/// Amort payments only occur at period-end dates strictly after the start date.
#[test]
fn test_linear_amort_no_event_at_issue_date() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-CF-LINEAR-ISSUE".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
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
        .amortization(AmortizationSpec::LinearBetween {
            start: issue, // start == issue
            end: maturity,
        })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let as_of = issue;

    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("cashflow schedule should succeed");

    // No amort event should occur on the issue date itself
    let amort_at_issue: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization && cf.get_date() == issue)
        .collect();
    assert!(
        amort_at_issue.is_empty(),
        "No amortization should be generated at the issue date, but found {} events",
        amort_at_issue.len()
    );

    // Four quarterly installments divide $1m equally.
    let amounts = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount())
        .collect::<Vec<_>>();
    assert_eq!(amounts, [250_000.0; 4]);
}

/// PercentOfRemainingPerPeriod with 100% (fraction 1) should fully amortize the loan.
/// After capping, total amortization equals the notional.
#[test]
fn test_percent_per_period_full_amort() {
    let loan = TermLoan::builder()
        .id("TL-CF-100PCT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Fixed {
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
        // 100% per period should amortize everything in Q1
        .amortization(AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::ONE,
        })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let as_of = date!(2025 - 01 - 01);

    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("cashflow schedule should succeed");

    // With 100% per period applied to current outstanding:
    // Q1: 100% × 1M = 1M (fully repaid in first period)
    // Q2-Q4: 0 (nothing left to amortize)
    let amounts = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount())
        .collect::<Vec<_>>();
    assert_eq!(amounts, [1_000_000.0]);
}

/// PercentOfOriginalPerPeriod produces flat dollar amortization each period.
/// All payments should be equal (original_notional * fraction).
#[test]
fn test_percent_of_original_notional_flat_dollar() {
    let notional = 10_000_000.0;
    let fraction = rust_decimal::Decimal::new(25, 3); // 2.5% per period
    let loan = TermLoan::builder()
        .id("TL-CF-FLAT-AMORT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2026 - 01 - 01)) // 1 year, 4 quarterly periods
        .rate(RateSpec::Fixed {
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
        .amortization(AmortizationSpec::PercentOfOriginalPerPeriod { fraction })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let as_of = date!(2025 - 01 - 01);

    let schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("cashflow schedule should succeed");

    let amort_amounts: Vec<f64> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount())
        .collect();

    // Should have 4 quarterly amort events
    assert_eq!(
        amort_amounts.len(),
        4,
        "Should have 4 quarterly amort events"
    );

    // Each payment should be exactly notional * bp / 10000 = 10M * 0.025 = 250,000
    let expected_payment = 250_000.0;
    for (i, amt) in amort_amounts.iter().enumerate() {
        assert!(
            (*amt - expected_payment).abs() < 0.01,
            "Amort payment {i} = {amt}, expected {expected_payment} (flat dollar)"
        );
    }
}

/// PercentOfOriginalPerPeriod vs PercentOfRemainingPerPeriod: flat dollar differs from geometric decay.
#[test]
fn test_flat_vs_geometric_amort_differ() {
    let notional = 10_000_000.0;
    let fraction = rust_decimal::Decimal::new(25, 3);
    let make_loan = |amort: AmortizationSpec, id: &str| {
        TermLoan::builder()
            .id(id.into())
            .currency(Currency::USD)
            .notional_limit(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .rate(RateSpec::Fixed {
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
            .amortization(amort)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(None)
            .attributes(Default::default())
            .build()
            .unwrap()
    };

    let loan_flat = make_loan(
        AmortizationSpec::PercentOfOriginalPerPeriod { fraction },
        "TL-FLAT",
    );
    let loan_geo = make_loan(
        AmortizationSpec::PercentOfRemainingPerPeriod { fraction },
        "TL-GEO",
    );

    let market = build_market_context();
    let as_of = date!(2025 - 01 - 01);

    let get_amorts = |loan: &TermLoan| -> Vec<f64> {
        let schedule = loan.cashflow_schedule(&market, as_of).unwrap();
        schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .map(|cf| cf.get_amount().amount())
            .collect()
    };

    let flat_amorts = get_amorts(&loan_flat);
    let geo_amorts = get_amorts(&loan_geo);

    // Hand schedule at 2.5% quarterly on $10m of original or remaining principal.
    assert_eq!(flat_amorts, [250_000.0; 4]);
    assert_eq!(
        geo_amorts,
        [250_000.0, 243_750.0, 237_656.25, 231_714.843_75]
    );
}

/// DDTL with partial draws: amortisation should be based on drawn principal,
/// not the full commitment limit.
#[test]
fn test_ddtl_partial_draw_amort_uses_funded_amount() {
    use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;
    use finstack_quant_valuations_fixed_income::term_loan::{CommitmentFeeBase, DdtlSpec};

    let issue = date!(2025 - 01 - 01);
    let commitment = 10_000_000.0;
    let drawn = 4_000_000.0; // Only 40% drawn
    let fraction = rust_decimal::Decimal::new(25, 3); // 2.5% per period

    let loan = TermLoan::builder()
        .id("TL-DDTL-AMORT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(commitment, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Fixed {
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
        .amortization(AmortizationSpec::PercentOfOriginalPerPeriod { fraction })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(commitment, Currency::USD).expect("valid money fixture"),
            availability_start: issue,
            availability_end: date!(2025 - 06 - 01),
            draws: vec![DrawEvent {
                date: issue,
                amount: Money::new(drawn, Currency::USD).expect("valid money fixture"),
            }],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(0),
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: None,
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let schedule = loan
        .cashflow_schedule(&market, issue)
        .expect("cashflow schedule should succeed");

    let amort_amounts: Vec<f64> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount())
        .collect();

    // Each payment should be based on drawn amount, not commitment limit:
    // drawn * bp / 10000 = 4M * 0.025 = 100,000 (not 250,000)
    assert_eq!(amort_amounts.len(), 4);
    let expected_payment = 100_000.0;
    for (i, amt) in amort_amounts.iter().enumerate() {
        assert!(
            (*amt - expected_payment).abs() < 0.01,
            "DDTL amort payment {i} = {amt}, expected {expected_payment} (based on drawn, not commitment)"
        );
    }
}

/// Commitment fees should use CFKind::CommitmentFee, not CFKind::Fee.
#[test]
fn test_commitment_fees_use_correct_kind() {
    use finstack_quant_valuations_fixed_income::term_loan::{CommitmentFeeBase, DdtlSpec};

    let issue = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-CF-FEEKIND".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(date!(2027 - 01 - 01))
        .rate(RateSpec::Fixed {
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
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            availability_start: issue,
            availability_end: date!(2026 - 01 - 01),
            draws: vec![],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(50), // 50bp commitment fee on undrawn
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: None,
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let market = build_market_context();
    let schedule = loan
        .cashflow_schedule(&market, issue)
        .expect("cashflow schedule should succeed");

    // Commitment fees should exist and use CommitmentFee kind
    let commitment_fees: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::CommitmentFee)
        .collect();
    assert!(
        !commitment_fees.is_empty(),
        "Commitment fees should use CFKind::CommitmentFee"
    );
    assert!(
        schedule
            .get_flows()
            .iter()
            .filter(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
            .all(|cf| cf.get_accrual().is_some()),
        "merging the commitment-fee leg must preserve coupon accrual metadata"
    );

    // No generic Fee kind should be used for commitment fees
    let generic_fees: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fee)
        .collect();
    // The only CFKind::Fee flows should be from upfront/OID fees, not commitment fees.
    // Since we have no upfront fee and no OID, there should be no generic fees.
    assert!(
        generic_fees.is_empty(),
        "Commitment fees should not use generic CFKind::Fee, found {} generic fee flows",
        generic_fees.len()
    );
}

// Margin step-up period semantics: LSTA convention says a margin change
// applies from the start of the NEXT interest period, never mid-period, and
// the fixed and floating branches must agree on this.

mod margin_stepup_period_semantics {
    use super::*;
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_fixed_income::loan_terms::MarginStep;
    use finstack_quant_valuations_fixed_income::term_loan::TermLoanCovenantEvents;
    use rust_decimal::Decimal;

    /// Off-cycle step date in the middle of the second quarterly period (must be rejected per Rec 07 §5).
    const OFF_GRID_STEP_DATE: finstack_quant_core::dates::Date = date!(2025 - 05 - 15);
    /// Exact start date of the third quarterly period.
    const ON_GRID_STEP_DATE: finstack_quant_core::dates::Date = date!(2025 - 07 - 01);

    fn stepup_covenants(date: finstack_quant_core::dates::Date) -> TermLoanCovenantEvents {
        TermLoanCovenantEvents {
            margin_steps: vec![MarginStep {
                date,
                delta_bp: rust_decimal_macros::dec!(100),
            }],
            ..Default::default()
        }
    }

    fn build_floating_loan(id: &str, covenants: Option<TermLoanCovenantEvents>) -> TermLoan {
        TermLoan::builder()
            .id(id.into())
            .currency(Currency::USD)
            .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .rate(RateSpec::Floating(FloatingRateSpec {
                index_id: "USD-SOFR".into(),
                forward_curve_id: Some(CurveId::from("USD-SOFR")),
                spread_bp: Decimal::from(200),
                gearing: Decimal::from(1),
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: Some(
                    finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
                ),
                reset_lag_days: 0,
                fixing_calendar_id: Some("weekends_only".into()),
                compounding:
                    finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
                        lookback_days: 0,
                    },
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
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(covenants)
            .attributes(Default::default())
            .build()
            .unwrap()
    }

    fn build_fixed_loan(id: &str, covenants: Option<TermLoanCovenantEvents>) -> TermLoan {
        TermLoan::builder()
            .id(id.into())
            .currency(Currency::USD)
            .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(65, 3),
            })
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(covenants)
            .attributes(Default::default())
            .build()
            .unwrap()
    }

    fn market_with_forward() -> MarketContext {
        let fwd =
            ForwardCurve::flat("USD-SOFR", date!(2025 - 01 - 01), 0.045, DayCount::Act360).unwrap();
        build_market_context()
            .insert(fwd)
            .expect("insert market curve")
    }

    // Shared calendar for the fixed and floating ACT/360 loans. The May 15
    // covenant takes effect on July 1, without creating a stub.
    fn assert_quarterly_schedule(loan: &TermLoan, kind: CFKind, expected: [(f64, f64); 4]) {
        let schedule = loan
            .cashflow_schedule(&market_with_forward(), date!(2025 - 01 - 01))
            .expect("quarterly loan schedule");
        let flows = schedule.get_flows();
        assert_eq!(flows.len(), 6);
        for (row, date, principal) in [
            (&flows[0], date!(2025 - 01 - 01), -10_000_000.0),
            (&flows[5], date!(2026 - 01 - 01), 10_000_000.0),
        ] {
            assert_eq!(row.get_kind(), CFKind::Notional);
            assert_eq!(row.get_date(), date);
            assert_eq!(row.get_amount().currency(), Currency::USD);
            assert_eq!(row.get_amount().amount(), principal);
        }

        let periods = [
            (date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
            (date!(2025 - 04 - 01), date!(2025 - 07 - 01)),
            (date!(2025 - 07 - 01), date!(2025 - 10 - 01)),
            (date!(2025 - 10 - 01), date!(2026 - 01 - 01)),
        ];
        for (coupon, ((start, end), (rate, amount))) in
            flows[1..5].iter().zip(periods.into_iter().zip(expected))
        {
            assert_eq!(coupon.get_kind(), kind);
            assert_eq!(coupon.get_date(), end);
            let accrual = coupon.get_accrual().as_ref().expect("coupon accrual");
            assert_eq!(accrual.get_start(), start);
            assert_eq!(accrual.get_end(), end);
            assert_eq!(coupon.get_amount().currency(), Currency::USD);
            assert!(
                (coupon.get_rate().expect("coupon rate") - rate).abs() < 1e-12,
                "{end}: {coupon:?}"
            );
            assert!(
                (coupon.get_amount().amount() - amount).abs() < 1e-6,
                "{end}: {coupon:?}"
            );
        }
    }

    // Offline decimal worksheet. The flat 4.5% continuous forward curve
    // gives these period rates for 90, 91, 92 and 92 days: every period starts and
    // ends on a weekday, so daily compounding telescopes to the same ACT/360 rate.
    // Each row gives the all-in decimal rate and USD payment on USD 10m.
    #[test]
    fn floating_coupons_without_margin_steps() {
        assert_quarterly_schedule(
            &build_floating_loan("TL-STEP-FL-BASE", None),
            CFKind::Floating,
            [
                (0.065_254_076_894_446, 163_135.192_236_114),
                (0.065_256_910_695_637, 164_954.968_702_860),
                (0.065_259_744_733_212, 166_774.903_207_097),
                (0.065_259_744_733_212, 166_774.903_207_097),
            ],
        );
    }

    #[test]
    fn test_floating_stepup_applies_from_next_period_start_without_stub() {
        // Rec 07 §5: off-grid margin step date must be rejected (no undisclosed forward snapping).
        let off_grid = TermLoan::builder()
            .id("TL-STEP-FL-OFFGRID".into())
            .currency(Currency::USD)
            .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .rate(build_floating_loan("TL-STEP-FL-REF", None).rate)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(Some(stepup_covenants(OFF_GRID_STEP_DATE)))
            .attributes(Default::default())
            .build()
            .expect_err("off-grid margin step date must be rejected");
        assert!(
            off_grid
                .to_string()
                .contains("must match an original coupon period start"),
            "{off_grid}"
        );

        assert_quarterly_schedule(
            &build_floating_loan("TL-STEP-FL", Some(stepup_covenants(ON_GRID_STEP_DATE))),
            CFKind::Floating,
            [
                (0.065_254_076_894_446, 163_135.192_236_114),
                (0.065_256_910_695_637, 164_954.968_702_860),
                (0.075_259_744_733_212, 192_330.458_762_653),
                (0.075_259_744_733_212, 192_330.458_762_653),
            ],
        );
    }

    #[test]
    fn test_fixed_stepup_applies_from_next_period_start_without_stub() {
        let off_grid = TermLoan::builder()
            .id("TL-STEP-FX-OFFGRID".into())
            .currency(Currency::USD)
            .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2026 - 01 - 01))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(65, 3),
            })
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(Some(stepup_covenants(OFF_GRID_STEP_DATE)))
            .attributes(Default::default())
            .build()
            .expect_err("off-grid margin step date must be rejected");
        assert!(
            off_grid
                .to_string()
                .contains("must match an original coupon period start"),
            "{off_grid}"
        );

        assert_quarterly_schedule(
            &build_fixed_loan("TL-STEP-FX", Some(stepup_covenants(ON_GRID_STEP_DATE))),
            CFKind::Fixed,
            [
                (0.065, 162_500.0),
                (0.065, 164_305.555_555_556),
                (0.075, 191_666.666_666_667),
                (0.075, 191_666.666_666_667),
            ],
        );
    }
}

// Loans that roll at month end. Published fixings set every rate, so each
// coupon is USD 100m times the rate times actual days over 360.
mod month_end_coupon_grid {
    use super::*;
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations_fixed_income::loan_terms::MarginStep;
    use finstack_quant_valuations_fixed_income::term_loan::{PikToggle, TermLoanCovenantEvents};
    use rust_decimal_macros::dec;
    use time::{Duration, Weekday};

    fn loan(
        issue: Date,
        maturity: Date,
        stub: StubKind,
        reset_frequency: Tenor,
        rate: RateSpec,
        covenants: TermLoanCovenantEvents,
    ) -> TermLoan {
        TermLoan::builder()
            .id("TL-MONTH-END".into())
            .currency(Currency::USD)
            .notional_limit(Money::from((100_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .rate(rate)
            .frequency(Tenor::quarterly())
            .reset_frequency_opt((reset_frequency != Tenor::quarterly()).then_some(reset_frequency))
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(stub)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(Some(covenants))
            .attributes(Default::default())
            .build()
            .expect("loan")
    }

    fn term_rate(index: &str) -> RateSpec {
        let spec: FloatingRateSpec = serde_json::from_value(serde_json::json!({
            "index_id": index,
            "forward_curve_id": index,
            "spread_bp": "0",
            "gearing": "1", "gearing_includes_spread": true, "compounding": "simple",
            "reset_lag_days": 2}))
        .expect("rate spec");
        RateSpec::Floating(spec)
    }

    /// Weekday fixings from `first` through `last`, and a curve for the rest.
    fn market(index: &str, first: Date, last: Date, fixing: impl Fn(Date) -> f64) -> MarketContext {
        let mut fixings = Vec::new();
        let mut day = first;
        while day <= last {
            if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
                fixings.push((day, fixing(day)));
            }
            day += Duration::days(1);
        }
        build_market_context()
            .insert(ForwardCurve::flat(index, last, 0.03, DayCount::Act360).expect("curve"))
            .expect("insert curve")
            .insert_series(
                ScalarTimeSeries::new(
                    format!("FIXING:{index}"),
                    fixings,
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("fixings"),
            )
    }

    /// Accrual start, accrual end and interest, cash or capitalized, including
    /// coupons already paid.
    fn interest(loan: &TermLoan, market: &MarketContext, as_of: Date) -> Vec<(Date, Date, f64)> {
        let mut rows: Vec<_> = loan
            .raw_cashflow_schedule(market, as_of)
            .expect("loan schedule")
            .get_flows()
            .iter()
            .filter_map(|flow| {
                let accrual = flow.get_accrual().as_ref()?;
                let amount = match flow.get_kind() {
                    CFKind::Pik => flow.get_principal_delta()?,
                    _ => flow.get_amount(),
                };
                Some((accrual.get_start(), accrual.get_end(), amount.amount()))
            })
            .collect();
        rows.sort_by_key(|row| row.0);
        rows
    }

    fn assert_rows(actual: &[(Date, Date, f64)], expected: &[(Date, Date, f64)], label: &str) {
        assert!(actual.len() >= expected.len(), "{label}: {actual:?}");
        for (row, wanted) in actual.iter().zip(expected) {
            assert_eq!((row.0, row.1), (wanted.0, wanted.1), "{label}");
            assert!(
                (row.2 - wanted.2).abs() < 1e-6,
                "{label}: {row:?} {wanted:?}"
            );
        }
    }

    /// Monthly coupons reset on the 30th, including the period ending in February. The index
    /// falls to 3.75% on 26 December and to 3.50% on 27 January.
    #[test]
    fn monthly_coupons_keep_the_30th_before_february() {
        let index = "USD-SOFR-1M";
        let as_of = date!(2026 - 02 - 27);
        let market = market(index, date!(2025 - 11 - 03), as_of, |day| {
            if day <= date!(2025 - 12 - 25) {
                0.04
            } else if day <= date!(2026 - 01 - 26) {
                0.0375
            } else {
                0.035
            }
        });
        for stub in [
            StubKind::None,
            StubKind::ShortFront,
            StubKind::LongFront,
            StubKind::ShortBack,
        ] {
            let loan = loan(
                date!(2025 - 11 - 30),
                date!(2026 - 11 - 30),
                stub,
                Tenor::monthly(),
                term_rate(index),
                TermLoanCovenantEvents::default(),
            );
            // 30, 31 and 29 days, USD 938,194.44 in all.
            assert_rows(
                &interest(&loan, &market, as_of),
                &[
                    (
                        date!(2025 - 11 - 30),
                        date!(2025 - 12 - 30),
                        333_333.333_333_333,
                    ),
                    (
                        date!(2025 - 12 - 30),
                        date!(2026 - 01 - 30),
                        322_916.666_666_667,
                    ),
                    (
                        date!(2026 - 01 - 30),
                        date!(2026 - 02 - 28),
                        281_944.444_444_444,
                    ),
                ],
                &format!("{stub:?}"),
            );
        }
    }

    /// A 25 bp step and a PIK election on 30 June 2026 change the coupons that
    /// start then. Earlier coupons keep their dates and amounts.
    #[test]
    fn a_step_or_pik_election_moves_no_other_coupon() {
        let (issue, maturity) = (date!(2024 - 12 - 31), date!(2027 - 12 - 31));
        let step = date!(2026 - 06 - 30);
        let as_of = date!(2026 - 12 - 30);
        let quarters = [
            (issue, date!(2025 - 03 - 31)),
            (date!(2025 - 03 - 31), date!(2025 - 06 - 30)),
            (date!(2025 - 06 - 30), date!(2025 - 09 - 30)),
            (date!(2025 - 09 - 30), date!(2025 - 12 - 31)),
            (date!(2025 - 12 - 31), date!(2026 - 03 - 31)),
            (date!(2026 - 03 - 31), step),
            (step, date!(2026 - 09 - 30)),
            (date!(2026 - 09 - 30), date!(2026 - 12 - 31)),
        ];
        // 90, 91, 92, 92, 90, 91, 92 and 92 days.
        let floating = [
            1_000_000.0,
            1_011_111.111_111_111,
            1_022_222.222_222_222,
            1_022_222.222_222_222,
            1_000_000.0,
            1_011_111.111_111_111,
            1_086_111.111_111_111,
            1_086_111.111_111_111,
        ];
        // The last amount accrues on 102,044,444.44.
        let fixed = [
            2_000_000.0,
            2_022_222.222_222_222,
            2_044_444.444_444_444,
            2_044_444.444_444_444,
            2_000_000.0,
            2_022_222.222_222_222,
            2_044_444.444_444_444,
            2_086_241.975_308_642,
        ];
        let margin = TermLoanCovenantEvents {
            margin_steps: vec![MarginStep {
                date: step,
                delta_bp: dec!(25),
            }],
            ..Default::default()
        };
        let pik = TermLoanCovenantEvents {
            pik_toggles: vec![PikToggle {
                date: step,
                enable_pik: true,
            }],
            ..Default::default()
        };
        let index = "USD-SOFR-3M";
        let market_3m = market(index, date!(2024 - 12 - 02), as_of, |_| 0.04);
        for stub in [StubKind::None, StubKind::ShortFront, StubKind::ShortBack] {
            for (label, rate, covenants, amounts) in [
                ("margin", term_rate(index), &margin, floating),
                (
                    "pik",
                    RateSpec::Fixed {
                        rate: rust_decimal::Decimal::new(8, 2),
                    },
                    &pik,
                    fixed,
                ),
            ] {
                let expected: Vec<_> = quarters
                    .iter()
                    .zip(amounts)
                    .map(|((start, end), amount)| (*start, *end, amount))
                    .collect();
                assert_rows(
                    &interest(
                        &loan(
                            issue,
                            maturity,
                            stub,
                            Tenor::quarterly(),
                            rate,
                            covenants.clone(),
                        ),
                        &market_3m,
                        as_of,
                    ),
                    &expected,
                    &format!("{label} {stub:?}"),
                );
            }
        }

        // Monthly earning periods retain their own anchored starts within quarterly payments.
        let index = "USD-SOFR-1M";
        let monthly = loan(
            issue,
            maturity,
            StubKind::ShortFront,
            Tenor::monthly(),
            term_rate(index),
            margin,
        );
        let rows = interest(
            &monthly,
            &market(index, date!(2024 - 12 - 02), as_of, |_| 0.04),
            as_of,
        );
        assert_rows(
            &rows[17..],
            &[
                (date!(2026 - 05 - 31), step, 333_333.333_333_333),
                (step, date!(2026 - 07 - 31), 365_972.222_222_222),
                (
                    date!(2026 - 07 - 31),
                    date!(2026 - 08 - 31),
                    365_972.222_222_222,
                ),
                (
                    date!(2026 - 08 - 31),
                    date!(2026 - 09 - 30),
                    354_166.666_666_667,
                ),
            ],
            "monthly resets",
        );
    }
}

/// Commitment fees accrue per sub-interval between draws but are paid once
/// per period on its payment date. A 10M DDTL, 50 bp on undrawn, draws 5M on
/// 2025-02-15 and closes on 2025-05-16:
/// - Q1 (paid 2025-04-01): 10M × 0.5% × 45/360 + 5M × 0.5% × 45/360 = 9,375.
/// - Q2 (paid 2025-07-01): 5M × 0.5% × 45/360 (Apr 1 → May 16) = 3,125.
#[test]
fn commitment_fees_are_paid_once_per_period_on_the_payment_date() {
    use finstack_quant_valuations_fixed_income::term_loan::{CommitmentFeeBase, DdtlSpec};

    let issue = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-CF-FEEDATE".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("money"))
        .issue_date(issue)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(10_000_000.0, Currency::USD).expect("money"),
            availability_start: issue,
            availability_end: date!(2025 - 05 - 16),
            draws: vec![DrawEvent {
                date: date!(2025 - 02 - 15),
                amount: Money::new(5_000_000.0, Currency::USD).expect("money"),
            }],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(50),
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: None,
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let schedule = loan
        .cashflow_schedule(&build_market_context(), issue)
        .expect("schedule");
    let fees: Vec<(finstack_quant_core::dates::Date, f64)> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::CommitmentFee)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    assert_eq!(fees.len(), 2, "{fees:?}");
    assert_eq!(fees[0].0, date!(2025 - 04 - 01));
    assert!((fees[0].1 - 9_375.0).abs() < 1e-6, "{fees:?}");
    assert_eq!(fees[1].0, date!(2025 - 07 - 01));
    assert!((fees[1].1 - 3_125.0).abs() < 1e-6, "{fees:?}");
}

#[test]
fn remaining_amortization_includes_same_date_pik() {
    let mut loan = TermLoan::example().unwrap();
    loan.issue_date = date!(2025 - 01 - 01);
    loan.maturity = date!(2027 - 01 - 01);
    loan.notional_limit = Money::new(100.0, Currency::USD).unwrap();
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.frequency = Tenor::annual();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.coupon_type = CouponType::Pik;
    loan.amortization = AmortizationSpec::PercentOfRemainingPerPeriod {
        fraction: rust_decimal::Decimal::new(5, 1),
    };
    let schedule = loan
        .cashflow_schedule(&build_market_context(), loan.issue_date)
        .unwrap();
    let amort: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount())
        .collect();
    assert_eq!(amort.len(), 2);
    assert!((amort[0] - 55.0).abs() < 1e-10);
    assert!((amort[1] - 30.25).abs() < 1e-10);
}

#[test]
fn ddtl_fixed_oid_stays_fixed_on_prior_draws_when_draw_stop_cancels_future_draws() {
    use finstack_quant_valuations_fixed_income::loan_terms::LoanScheduleAdjustments;

    let issue = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-DDTL-FIXED-OID-STOP".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("money"))
        .issue_date(issue)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(DdtlSpec {
            commitment: Money::new(10_000_000.0, Currency::USD).expect("money"),
            availability_start: issue,
            availability_end: date!(2025 - 12 - 31),
            draws: vec![
                DrawEvent {
                    date: date!(2025 - 03 - 15),
                    amount: Money::new(6_000_000.0, Currency::USD).expect("money"),
                },
                DrawEvent {
                    date: date!(2025 - 09 - 15),
                    amount: Money::new(4_000_000.0, Currency::USD).expect("money"),
                },
            ],
            commitment_steps: vec![],
            usage_fee_bp: rust_decimal_macros::dec!(0),
            commitment_fee_bp: rust_decimal_macros::dec!(0),
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: Some(OidPolicy::WithheldAmount(
                Money::new(100_000.0, Currency::USD).expect("money"),
            )),
        }))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .expect("ddtl loan");
    let market = build_market_context();

    // Full schedule: 60% / 40% contractual allocation -> -5,940,000 and -3,960,000.
    let full = loan.cashflow_schedule(&market, issue).expect("full");
    let full_draws: Vec<(finstack_quant_core::dates::Date, f64)> = full
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() < 0.0)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    assert_eq!(
        full_draws,
        vec![
            (date!(2025 - 03 - 15), -5_940_000.0),
            (date!(2025 - 09 - 15), -3_960_000.0),
        ]
    );

    // Dynamic draw_stop on 2025-06-01 cancels draw 2; draw 1's OID stays fixed at 60,000.
    let stopped = loan
        .cashflow_schedule_with_adjustments(
            &market,
            issue,
            &LoanScheduleAdjustments {
                draw_stop: Some(date!(2025 - 06 - 01)),
                ..Default::default()
            },
        )
        .expect("draw_stop after draw 1");
    let stopped_draws: Vec<(finstack_quant_core::dates::Date, f64)> = stopped
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() < 0.0)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    assert_eq!(stopped_draws, vec![(date!(2025 - 03 - 15), -5_940_000.0)]);

    // Dynamic draw_stop before all draws leaves zero active draws with nonzero fixed OID -> Err.
    let empty_err = loan
        .cashflow_schedule_with_adjustments(
            &market,
            issue,
            &LoanScheduleAdjustments {
                draw_stop: Some(date!(2025 - 02 - 01)),
                ..Default::default()
            },
        )
        .expect_err("nonzero fixed OID with zero active draws must error");
    assert!(
        empty_err
            .to_string()
            .contains("no active eligible DDTL draws"),
        "{empty_err}"
    );
}

#[test]
fn dynamic_margin_steps_reject_off_grid_and_contradictory_same_date_events() {
    use finstack_quant_valuations_fixed_income::loan_terms::{LoanScheduleAdjustments, MarginStep};

    let issue = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-DYN-STEPS".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("money"))
        .issue_date(issue)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .expect("loan");
    let market = build_market_context();

    let off_grid = [MarginStep {
        date: date!(2025 - 05 - 15),
        delta_bp: rust_decimal_macros::dec!(50),
    }];
    let err = loan
        .cashflow_schedule_with_adjustments(
            &market,
            issue,
            &LoanScheduleAdjustments {
                margin_steps: &off_grid,
                ..Default::default()
            },
        )
        .expect_err("off-grid dynamic margin step must error");
    assert!(
        err.to_string()
            .contains("does not start an original coupon period"),
        "{err}"
    );

    let conflicting = [
        MarginStep {
            date: date!(2025 - 07 - 01),
            delta_bp: rust_decimal_macros::dec!(50),
        },
        MarginStep {
            date: date!(2025 - 07 - 01),
            delta_bp: rust_decimal_macros::dec!(-25),
        },
    ];
    let err = loan
        .cashflow_schedule_with_adjustments(
            &market,
            issue,
            &LoanScheduleAdjustments {
                margin_steps: &conflicting,
                ..Default::default()
            },
        )
        .expect_err("contradictory same-date margin steps must error");
    assert!(err.to_string().contains("contradictory"), "{err}");
}
