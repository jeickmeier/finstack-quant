//! Yield to worst tests.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations_fixed_income::term_loan::{
    CommitmentFeeBase, DdtlSpec, LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use time::macros::date;

use finstack_quant_valuations_test_support::test_helpers::flat_discount_curve;

#[test]
fn test_ytw_is_minimum_of_ytm_and_ytc() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-YTW-001".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2029 - 01 - 01))
        .rate(RateSpec::Fixed { rate: 0.06 })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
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

    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2027 - 01 - 01),
            price_pct_of_par: 101.0,
            call_type: LoanCallType::Hard,
        }],
    });

    let disc_curve = flat_discount_curve(0.05, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let result = loan.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Ytm, MetricId::Ytw, MetricId::Ytc],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let result = result.unwrap();
    let ytm = *result.measures.get("ytm").unwrap();
    let ytc = *result.measures.get("ytc").unwrap();
    let ytw = *result.measures.get("ytw").unwrap();

    // YTW must be minimum of YTM and YTC
    assert!(ytw <= ytm + 1e-12);
    assert!(ytw <= ytc + 1e-12);
}

/// Regression test: callable AMORTIZING loan where call falls on a coupon date.
///
/// Verifies YTW == min(YTC, YTM) even when there is amortization at the call date.
/// This exercises the kind-aware flow filtering in `solve_irr_to_exercise` which
/// must include the coupon at the call date while excluding amortization/notional.
#[test]
fn test_ytw_callable_amortizing_loan_coupon_on_call_date() {
    // Arrange: quarterly loan with 2.5% per-period amortization, callable at 102%
    // on a date that coincides with a quarterly coupon date.
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let call_date = date!(2027 - 07 - 01); // mid-life, coincides with quarterly coupon

    let mut loan = TermLoan::builder()
        .id("TL-YTW-AMORT-CALL".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(RateSpec::Fixed { rate: 0.06 })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::new(25, 3),
        }) // 2.5% per quarter
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: call_date,
            price_pct_of_par: 102.0,
            call_type: LoanCallType::Hard,
        }],
    });

    let disc_curve = flat_discount_curve(0.05, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Ytw, MetricId::Ytc],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");

    let ytm = *result.measures.get("ytm").unwrap();
    let ytc = *result.measures.get("ytc").unwrap();
    let ytw = *result.measures.get("ytw").unwrap();

    // Assert: all yields must be finite and positive
    assert!(ytm.is_finite() && ytm > 0.0, "YTM = {ytm}");
    assert!(ytc.is_finite() && ytc > 0.0, "YTC = {ytc}");
    assert!(ytw.is_finite() && ytw > 0.0, "YTW = {ytw}");

    // Assert: YTW <= min(YTM, YTC) with tolerance for IRR convergence
    let expected_min = ytm.min(ytc);
    assert!(
        ytw <= expected_min + 1e-8,
        "YTW ({ytw}) should be <= min(YTM={ytm}, YTC={ytc}) = {expected_min}"
    );

    // Assert: YTW should be very close to the minimum
    assert!(
        (ytw - expected_min).abs() < 1e-6,
        "YTW ({ytw}) should approximately equal min(YTM, YTC) = {expected_min}"
    );
}

fn noncallable_ddtl_with_future_draws(second_draw_date: Date) -> TermLoan {
    let as_of = date!(2025 - 01 - 01);
    let ddtl = DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: date!(2025 - 01 - 01),
        availability_end: date!(2025 - 12 - 31),
        draws: vec![
            DrawEvent {
                date: date!(2025 - 03 - 15),
                amount: Money::new(6_000_000.0, Currency::USD).expect("valid money fixture"),
            },
            DrawEvent {
                date: second_draw_date,
                amount: Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
            },
        ],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: None,
    };

    TermLoan::builder()
        .id("TL-YTW-DDTL-FUNDING".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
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
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(Some(ddtl))
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap()
}

/// Regression: a non-callable DDTL loan with future draws before its first
/// coupon has a conventional cashflow pattern, and its YTW must equal YTM.
/// `solve_irr_to_exercise` previously excluded the negative funding legs
/// while still crediting the redemption of the balances those draws create.
#[test]
fn test_ytw_matches_ytm_for_noncallable_ddtl_with_future_draws() {
    let as_of = date!(2025 - 01 - 01);
    // Both future funding obligations precede the first quarterly coupon on
    // April 1, preserving the unique-return IRR contract's single sign change.
    let loan = noncallable_ddtl_with_future_draws(date!(2025 - 03 - 31));

    let disc_curve = flat_discount_curve(0.05, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");
    let schedule = loan.cashflow_schedule(&market, as_of).expect("cashflows");
    let funding: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_amount().amount() < 0.0)
        .map(|flow| (flow.get_date(), flow.get_amount().amount()))
        .collect();
    assert_eq!(
        funding,
        vec![
            (date!(2025 - 03 - 15), -6_000_000.0),
            (date!(2025 - 03 - 31), -4_000_000.0),
        ],
        "the equality regression must retain both future funding obligations"
    );

    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Ytw],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");

    let ytm = *result.measures.get("ytm").unwrap();
    let ytw = *result.measures.get("ytw").unwrap();

    assert!(ytm.is_finite(), "YTM = {ytm}");
    assert!(
        (ytw - ytm).abs() < 1e-6,
        "Non-callable DDTL loan must have YTW == YTM: ytw={ytw}, ytm={ytm}"
    );
}

/// Coupons received before a later DDTL draw create multiple sign changes.
/// Both yield metrics must propagate the shared IRR engine's rejection of
/// this nonconventional cashflow pattern rather than select an arbitrary root.
#[test]
fn test_ddtl_yields_reject_draws_after_coupon_receipts() {
    let as_of = date!(2025 - 01 - 01);
    let loan = noncallable_ddtl_with_future_draws(date!(2025 - 09 - 15));
    let market = MarketContext::new()
        .insert(flat_discount_curve(0.05, as_of, "USD-OIS"))
        .expect("insert market curve");

    loan.value(&market, as_of)
        .expect("nonconventional funding cashflows still have a model PV");
    for metric in [MetricId::Ytm, MetricId::Ytw] {
        let error = loan
            .price_with_metrics(
                &market,
                as_of,
                std::slice::from_ref(&metric),
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect_err("yield requires a conventional cashflow sign pattern");
        let message = error.to_string();
        assert!(
            message.contains("IRR requires exactly one sign change after netting; found 3"),
            "{metric:?}: {message}"
        );
    }
}

/// Regression: a seasoned loan whose only call provision is PAST-dated is a
/// STANDING provision — callable today at that price. Quoted above par, its
/// yield-to-worst must reflect an immediate call at the next coupon date and
/// come in below YTM (previously past-dated provisions were dropped and YTW
/// silently collapsed to YTM).
#[test]
fn test_ytw_includes_standing_call_for_seasoned_callable_loan() {
    let as_of = date!(2025 - 06 - 15);
    let mut loan = TermLoan::builder()
        .id("TL-YTW-STANDING-CALL".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2024 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed { rate: 0.06 })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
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

    // Soft-call protection expired 2024-07-01: standing par call ever since.
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2024 - 07 - 01),
            price_pct_of_par: 100.0,
            call_type: LoanCallType::Hard,
        }],
    });
    loan.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(101.0);

    let disc_curve = flat_discount_curve(0.05, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Ytw, MetricId::Ytc],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");

    let ytm = *result.measures.get("ytm").unwrap();
    let ytc = *result.measures.get("ytc").unwrap();
    let ytw = *result.measures.get("ytw").unwrap();

    // Paying 101 for a loan callable at par imminently: the worst yield is the
    // near-term call, far below the hold-to-maturity yield.
    assert!(
        ytw < ytm - 1e-3,
        "Standing par call must pull YTW below YTM for a premium-priced loan: \
         ytw={ytw}, ytm={ytm}"
    );
    assert!(
        ytw <= ytc + 1e-12,
        "YTW ({ytw}) must not exceed YTC ({ytc})"
    );
}

#[test]
fn test_ytw_uses_quoted_clean_price_pct_when_present() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-YTW-QUOTE".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2029 - 01 - 01))
        .rate(RateSpec::Fixed { rate: 0.06 })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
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

    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2027 - 01 - 01),
            price_pct_of_par: 101.0,
            call_type: LoanCallType::Hard,
        }],
    });

    let disc_curve = flat_discount_curve(0.05, as_of, "USD-OIS");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let base = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytw],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytw_base = *base.measures.get("ytw").unwrap();

    loan.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);
    let quoted = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytw],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytw_quoted = *quoted.measures.get("ytw").unwrap();

    assert!(
        ytw_quoted > ytw_base,
        "Lower quoted clean price should increase YTW: base={ytw_base}, quoted={ytw_quoted}"
    );
}

/// Semi-annual fixed loan maturing on Saturday 2029-12-15, so the final coupon
/// and redemption settle on Monday 2029-12-17 under `convention`.
fn weekend_maturity_loan(convention: BusinessDayConvention) -> TermLoan {
    TermLoan::builder()
        .id("TL-YTW-WEEKEND-MAT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 15))
        .maturity(date!(2029 - 12 - 15))
        .rate(RateSpec::Fixed { rate: 0.06 })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(convention)
        .calendar_id_opt(None)
        .stub(StubKind::ShortFront)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .expect("valid weekend-maturity loan")
}

fn yields(loan: &TermLoan, as_of: Date) -> (f64, f64, f64) {
    let market = MarketContext::new()
        .insert(flat_discount_curve(0.05, as_of, "USD-OIS"))
        .expect("insert market curve");
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Ytw, MetricId::Ytc],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");
    (
        *result.measures.get("ytm").expect("ytm"),
        *result.measures.get("ytw").expect("ytw"),
        *result.measures.get("ytc").expect("ytc"),
    )
}

#[test]
fn test_ytw_equals_ytm_when_weekend_maturity_rolls_final_payment() {
    let as_of = date!(2025 - 01 - 15);
    for convention in [
        BusinessDayConvention::Following,
        BusinessDayConvention::ModifiedFollowing,
    ] {
        let loan = weekend_maturity_loan(convention);
        let final_date = loan
            .dated_cashflows(&MarketContext::new(), as_of)
            .expect("cashflows")
            .last()
            .expect("final flow")
            .0;
        assert_eq!(
            final_date,
            date!(2029 - 12 - 17),
            "fixture must roll the final payment past the unadjusted maturity"
        );

        let (ytm, ytw, _) = yields(&loan, as_of);
        assert!(
            (ytw - ytm).abs() < 1e-12,
            "{convention:?}: non-callable YTW must equal YTM: ytw={ytw}, ytm={ytm}"
        );
    }
}

#[test]
fn test_ytw_maturity_leg_includes_rolled_final_payment_for_callable_loan() {
    let as_of = date!(2025 - 01 - 15);
    let noncallable = weekend_maturity_loan(BusinessDayConvention::ModifiedFollowing);
    let (ytm, _, _) = yields(&noncallable, as_of);

    let mut loan = noncallable;
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2027 - 06 - 15),
            price_pct_of_par: 104.0,
            call_type: LoanCallType::Hard,
        }],
    });
    let (ytm_callable, ytw, ytc) = yields(&loan, as_of);

    // A call well above par makes the maturity leg the worst case, so YTW is
    // the maturity yield including the rolled final coupon and redemption.
    assert!(
        ytc > ytm_callable,
        "call must not be the worst leg: ytc={ytc}, ytm={ytm_callable}"
    );
    assert!(
        (ytw - ytm_callable).abs() < 1e-12,
        "callable YTW maturity leg must equal YTM: ytw={ytw}, ytm={ytm_callable}"
    );
    assert!(ytm.is_finite() && ytw > 0.0, "ytw={ytw}");
}

#[test]
fn test_yt2y_capped_at_weekend_maturity_equals_ytm() {
    // Two-year horizon lies past maturity, so YT2Y is the hold-to-maturity
    // yield and must keep the final payment rolled to Monday.
    let as_of = date!(2028 - 06 - 14);
    let loan = weekend_maturity_loan(BusinessDayConvention::ModifiedFollowing);
    let market = MarketContext::new()
        .insert(flat_discount_curve(0.05, as_of, "USD-OIS"))
        .expect("insert market curve");
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Yt2y],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");
    let ytm = *result.measures.get("ytm").expect("ytm");
    let yt2y = *result.measures.get("yt2y").expect("yt2y");
    assert!(
        (yt2y - ytm).abs() < 1e-12,
        "YT2Y capped at maturity must equal YTM: yt2y={yt2y}, ytm={ytm}"
    );
}
