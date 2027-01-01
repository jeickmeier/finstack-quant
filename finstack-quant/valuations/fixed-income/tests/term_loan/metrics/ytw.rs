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

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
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
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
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
    let ytm = *result.get_measures().get("ytm").unwrap();
    let ytc = *result.get_measures().get("ytc").unwrap();
    let ytw = *result.get_measures().get("ytw").unwrap();

    // Independent ACT/360 XIRRs on the settlement value from a daily ACT/365F
    // Ho-Lee rollback starting at `as_of` (1,461 steps). The 2027 call at 101 is worst.
    assert!((ytm - 0.055_335_351_620).abs() < 1e-9, "{ytm}");
    assert!((ytc - 0.055_227_268_702).abs() < 1e-9, "{ytc}");
    assert!((ytw - 0.055_227_268_702).abs() < 1e-9, "{ytw}");
}

/// Regression test: callable AMORTIZING loan where call falls on a coupon date.
///
/// Verifies YTW == min(YTC, YTM) even when there is amortization at the call date.
/// This exercises the kind-aware flow filtering in `solve_irr_to_exercise` which
/// includes the call-date coupon and scheduled principal before redemption.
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
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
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

    let ytm = *result.get_measures().get("ytm").unwrap();
    let ytc = *result.get_measures().get("ytc").unwrap();
    let ytw = *result.get_measures().get("ytw").unwrap();

    // Independent daily ACT/365F Ho-Lee rollback from `as_of` (1,826 steps) on
    // a 2.5%-of-remaining quarterly amortizer; includes July 1 cash interest
    // and principal before the 102 call. Maturity is the worst redemption date.
    assert!((ytm - 0.054_138_047_907).abs() < 1e-9, "{ytm}");
    assert!((ytc - 0.055_901_914_360).abs() < 1e-9, "{ytc}");
    assert!((ytw - 0.054_138_047_907).abs() < 1e-9, "{ytw}");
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

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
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

    let ytm = *result.get_measures().get("ytm").unwrap();
    let ytw = *result.get_measures().get("ytw").unwrap();

    assert!(ytm.is_finite(), "YTM = {ytm}");
    assert!(
        (ytw - ytm).abs() < 1e-6,
        "Non-callable DDTL loan must have YTW == YTM: ytw={ytw}, ytm={ytm}"
    );
}

/// Coupons received before a later DDTL draw create multiple sign changes.
/// The yields still solve: the price leg is the settlement-date model PV on a
/// flat 5% continuous ACT/360 curve, so every flow is discounted from
/// settlement by `exp(-0.05 * days / 360)` and the ACT/360 effective yield
/// `q = exp(0.05) - 1 = 0.051271096376024040` is a root of the yield
/// equation, whatever the sign pattern.
#[test]
fn test_ddtl_yields_solve_draws_after_coupon_receipts() {
    let as_of = date!(2025 - 01 - 01);
    let loan = noncallable_ddtl_with_future_draws(date!(2025 - 09 - 15));
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");

    for metric in [MetricId::Ytm, MetricId::Ytw] {
        let result = loan
            .price_with_metrics(
                &market,
                as_of,
                std::slice::from_ref(&metric),
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("multi-sign-change yield solves");
        let value = *result
            .get_measures()
            .get(metric.as_str())
            .expect("yield present");
        assert!(
            (value - 0.051_271_096_376_024_04).abs() < 1e-9,
            "{metric:?}: {value}"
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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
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

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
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

    let ytm = *result.get_measures().get("ytm").unwrap();
    let ytc = *result.get_measures().get("ytc").unwrap();
    let ytw = *result.get_measures().get("ytw").unwrap();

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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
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
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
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
    let ytw_base = *base.get_measures().get("ytw").unwrap();

    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(95.0);
    let quoted = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytw],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytw_quoted = *quoted.get_measures().get("ytw").unwrap();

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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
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
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");
    let ids: &[MetricId] = if loan.call_schedule.is_some() {
        &[MetricId::Ytm, MetricId::Ytw, MetricId::Ytc]
    } else {
        // Non-callable loans have no yield-to-call candidate (Rec 09).
        assert!(
            loan.price_with_metrics(
                &market,
                as_of,
                &[MetricId::Ytc],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .is_err(),
            "ytc must fail on non-callable loan"
        );
        &[MetricId::Ytm, MetricId::Ytw]
    };
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            ids,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");
    let ytm = *result.get_measures().get("ytm").expect("ytm");
    let ytw = *result.get_measures().get("ytw").expect("ytw");
    let ytc = result.get_measures().get("ytc").copied().unwrap_or(ytm);
    (ytm, ytw, ytc)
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
            .get_settlements(&MarketContext::new(), as_of, as_of, true)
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
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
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
fn a_horizon_yield_past_maturity_is_unavailable() {
    let as_of = date!(2028 - 06 - 14);
    let loan = weekend_maturity_loan(BusinessDayConvention::ModifiedFollowing);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");
    let error = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Yt2y],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("the exit is six months after maturity")
        .to_string();
    assert!(
        error.contains("2 years after settlement, on 2030-06-16, falls after maturity"),
        "{error}"
    );
}

#[test]
fn standing_call_window_enumerates_interior_cuts_and_reports_co_minimizers() {
    use finstack_quant_valuations_fixed_income::loan_terms::MarginStep;
    use finstack_quant_valuations_fixed_income::term_loan::{
        TermLoanCovenantEvents, TermLoanWorkoutKind, evaluate_ytw,
    };

    // Part 1: 3Y annual Act/365F loan with coupons Y1=6%, Y2=6%, Y3=12%, quoted at 99.
    // Single standing par call opens on 2026-01-01.
    // Cut 1 (2026-01-01): 7.070707%; interior cut 2 (2027-01-01): 6.5496415305%;
    // maturity (2028-01-01): 8.2336743910%. Interior cut 2 is strictly worst.
    let as_of = date!(2025 - 01 - 01);
    let mut interior = TermLoan::builder()
        .id("TL-YTW-STANDING-INTERIOR".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(100.0, Currency::USD).expect("money"))
        .issue_date(as_of)
        .maturity(date!(2028 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::ANNUAL)
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .covenants_opt(Some(TermLoanCovenantEvents {
            margin_steps: vec![MarginStep {
                date: date!(2027 - 01 - 01),
                delta_bp: rust_decimal_macros::dec!(600),
            }],
            ..Default::default()
        }))
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2026 - 01 - 01),
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .expect("interior standing-call loan");
    interior
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(99.0);
    interior
        .instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);

    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act365F))
        .expect("market");
    let interior_schedule = interior
        .cashflow_schedule(&market, as_of)
        .expect("interior schedule");
    let detail = evaluate_ytw(
        &interior,
        &interior_schedule,
        &market,
        as_of,
        Money::new(99.0, Currency::USD).expect("target"),
    )
    .expect("evaluate_ytw");
    assert!(
        (detail.yield_to_worst - 0.065_496_415_305).abs() < 1e-9,
        "{detail:?}"
    );
    assert_eq!(detail.co_minimizers.len(), 1);
    assert_eq!(detail.co_minimizers[0].kind, TermLoanWorkoutKind::Call);
    assert_eq!(detail.co_minimizers[0].date, date!(2027 - 01 - 01));

    // Part 2: 2Y annual 6% Act/365F par loan with standing par call at 2026-01-01.
    // Both Call(2026-01-01) and Maturity(2027-01-01) yield exactly 6.000000%.
    let mut tied = TermLoan::builder()
        .id("TL-YTW-COMIN".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(100.0, Currency::USD).expect("money"))
        .issue_date(as_of)
        .maturity(date!(2027 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::ANNUAL)
        .day_count(DayCount::Act365F)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2026 - 01 - 01),
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .expect("tied par loan");
    tied.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    tied.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);

    let tied_schedule = tied
        .cashflow_schedule(&market, as_of)
        .expect("tied schedule");
    let tied_detail = evaluate_ytw(
        &tied,
        &tied_schedule,
        &market,
        as_of,
        Money::new(100.0, Currency::USD).expect("target"),
    )
    .expect("tied evaluate_ytw");
    assert!(
        (tied_detail.yield_to_worst - 0.06).abs() < 1e-12,
        "{tied_detail:?}"
    );
    assert_eq!(tied_detail.co_minimizers.len(), 2, "{tied_detail:?}");
    assert!(
        tied_detail
            .co_minimizers
            .iter()
            .any(|c| c.kind == TermLoanWorkoutKind::Call && c.date == date!(2026 - 01 - 01))
    );
    assert!(
        tied_detail
            .co_minimizers
            .iter()
            .any(|c| c.kind == TermLoanWorkoutKind::Maturity && c.date == date!(2027 - 01 - 01))
    );
}
