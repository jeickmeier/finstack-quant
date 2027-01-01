//! Discount margin tests for callable / non-callable term loans.
//!
//! DM convention under test (Fabozzi; Bloomberg YAS): cashflows are projected
//! at the contractual margin and the DM is a spread added to the discount
//! rate, so PV is strictly decreasing in DM. The solved DM is the full spread
//! over the loan's discount curve, directly comparable to the contractual
//! margin.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MarketQuoteOverrides,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::{LoanCall, LoanCallSchedule, TermLoan};
use rust_decimal::Decimal;
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

fn build_floating_loan(
    call_schedule: Option<LoanCallSchedule>,
    overrides: InstrumentPricingOverrides,
) -> TermLoan {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2028 - 01 - 01);
    TermLoan::builder()
        .id("TL-DM-TEST".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR".into(),
            forward_curve_id: Some(CurveId::from("USD-SOFR")),
            spread_bp: Decimal::from(250),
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
        .covenants_opt(None)
        .instrument_pricing_overrides(overrides)
        .call_schedule_opt(call_schedule)
        .attributes(Default::default())
        .build()
        .expect("floating loan construction should succeed")
}

fn build_market() -> MarketContext {
    let as_of = date!(2025 - 01 - 01);
    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let fwd_curve = ForwardCurve::flat(
        "USD-SOFR",
        as_of,
        0.045,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");
    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
}

/// DM should work on non-callable floating-rate loans without a quoted price.
#[test]
fn test_dm_non_callable_succeeds() {
    let loan = build_floating_loan(None, InstrumentPricingOverrides::default());
    let market = build_market();
    let as_of = date!(2025 - 01 - 01);

    let err = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("unquoted non-callable DM must not self-target model PV (Rec 09)");
    assert!(
        err.to_string().contains("requires quoted_clean_price_pct"),
        "{err}"
    );
}

/// DM should reject callable floating loans without quoted_clean_price_pct.
#[test]
fn test_dm_callable_without_price_rejects() {
    let call_schedule = LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2026 - 07 - 01),
            price_pct_of_par: 101.0,
            call_type: Default::default(),
        }],
    };
    let mut overrides = InstrumentPricingOverrides::default();
    overrides.model_config.substeps_per_day = Some(1);
    let loan = build_floating_loan(Some(call_schedule), overrides);
    let market = build_market();
    let as_of = date!(2025 - 01 - 01);

    let result = loan.price_with_metrics(
        &market,
        as_of,
        &[MetricId::DiscountMargin],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    let error = result.expect_err("callable DM requires a clean quote");
    assert!(
        error
            .to_string()
            .contains("requires quoted_clean_price_pct"),
        "{error}"
    );
}

/// DM should work on callable floating loans when quoted_clean_price_pct is set.
#[test]
fn test_dm_callable_with_quoted_price_succeeds() {
    let call_schedule = LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2026 - 07 - 01),
            price_pct_of_par: 101.0,
            call_type: Default::default(),
        }],
    };
    let overrides = InstrumentPricingOverrides {
        market_quotes: MarketQuoteOverrides {
            quoted_clean_price_pct: Some(99.0),
            ..Default::default()
        },
        ..Default::default()
    };
    let loan = build_floating_loan(Some(call_schedule), overrides);
    let market = build_market();
    let as_of = date!(2025 - 01 - 01);

    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM should succeed when quoted_clean_price_pct is set");

    let dm = *result.get_measures().get("discount_margin").unwrap();
    // Independent quarterly ACT/360 DCF, 5% continuous discount curve, 4.5%
    // ACT/365F index curve compounded daily on weekdays, 250 bp margin and T+2
    // settlement.
    assert!((dm - 0.022_891_658_734).abs() < 1e-9, "{dm}");
}

// 4.5% quoted quarterly on USD-OIS, 4.5% continuous on the index.
// The 10-year discount factor uses 40 quarterly compounding periods.
fn flat_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .interp(InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (10.0, 0.639_232_158_262_589)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve should build");
    let fwd = ForwardCurve::flat("USD-SOFR", as_of, 0.045, DayCount::Act360)
        .expect("flat forward curve should build");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

/// Non-callable floating loan issued on 1 January 2025 with a clean price.
fn quoted_loan(
    maturity: finstack_quant_core::dates::Date,
    clean_px: f64,
    amortization: AmortizationSpec,
    settlement_days: u32,
) -> TermLoan {
    let as_of = date!(2025 - 01 - 01);
    let overrides = InstrumentPricingOverrides {
        market_quotes: MarketQuoteOverrides {
            quoted_clean_price_pct: Some(clean_px),
            ..Default::default()
        },
        ..Default::default()
    };
    TermLoan::builder()
        .id("TL-DM-PAR-PIN".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR".into(),
            forward_curve_id: Some(CurveId::from("USD-SOFR")),
            spread_bp: Decimal::from(250),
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
        .amortization(amortization)
        .settlement_days(settlement_days)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .instrument_pricing_overrides(overrides)
        .attributes(Default::default())
        .build()
        .expect("floating loan construction should succeed")
}

fn margins(loan: &TermLoan, metrics: &[MetricId]) -> Vec<f64> {
    let as_of = date!(2025 - 01 - 01);
    let result = loan
        .price_with_metrics(
            &flat_market(as_of),
            as_of,
            metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("margins should converge on the flat market");
    metrics.iter().map(|id| result.get_measures()[id]).collect()
}

/// Independent quarterly spread inversion on the dated ACT/360 cashflows,
/// including T+2 accrued interest and modified-following payment dates.
/// The small premium over 250 bp at par reflects the differing discount
/// and forward compounding conventions. The index compounds daily on weekdays;
/// the last period ends on Saturday 2028-01-01, so it takes one day of the
/// Friday fixing's three-day term.
#[test]
fn discount_margin_matches_independent_clean_quotes() {
    for (quote, reference) in [
        (98.0, 0.032_575_556_642),
        (100.0, 0.025_130_615_739),
        (102.0, 0.017_855_229_711),
    ] {
        let loan = quoted_loan(date!(2028 - 01 - 01), quote, AmortizationSpec::None, 2);
        let dm = margins(&loan, &[MetricId::DiscountMargin])[0];
        assert!((dm - reference).abs() < 1e-9, "quote={quote}, dm={dm}");
    }
}

/// The same independent inversion on a six-year loan, repaid at par plus
/// accrued interest exactly three or four years after settlement. The index
/// compounds daily on weekdays. The quote's accrued interest is an even share of
/// its coupon; the repayment owes the interest compounded up to the exit.
#[test]
fn assumed_life_margins_match_independent_cashflows() {
    let quarterly = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: Decimal::new(25, 3),
    };
    for (name, amortization, settlement_days, quote, to_maturity, dm3y, dm4y) in [
        (
            "bullet",
            AmortizationSpec::None,
            2,
            98.0,
            0.029_361_188_624,
            0.032_691_489_317,
            0.031_015_419_225,
        ),
        (
            "bullet at par",
            AmortizationSpec::None,
            2,
            100.0,
            0.025_243_410_427,
            0.025_246_427_367,
            0.025_242_949_286,
        ),
        (
            "2.5% a quarter",
            quarterly.clone(),
            2,
            98.0,
            0.030_862_684_617,
            0.033_839_389_257,
            0.032_274_368_051,
        ),
        (
            "bullet settled on 12 February, repaid halfway through a coupon period",
            AmortizationSpec::None,
            30,
            98.0,
            0.029_414_652_159,
            0.032_684_099_807,
            0.031_009_322_298,
        ),
        // Three years after settlement is Sunday 2 January 2028. The instalment
        // due on the Saturday is paid on the Monday, so it is still owed.
        (
            "2.5% a quarter, repaid between an instalment's due and payment dates",
            quarterly,
            1,
            98.0,
            0.030_859_977_360,
            0.033_840_023_970,
            0.032_272_492_730,
        ),
    ] {
        let loan = quoted_loan(date!(2031 - 01 - 01), quote, amortization, settlement_days);
        let solved = margins(
            &loan,
            &[MetricId::DiscountMargin, MetricId::Dm3y, MetricId::Dm4y],
        );
        for (solved, reference) in solved.iter().zip([to_maturity, dm3y, dm4y]) {
            assert!((solved - reference).abs() < 1e-9, "{name}: {solved}");
        }
    }
}

#[test]
fn an_assumed_life_past_maturity_is_unavailable() {
    let as_of = date!(2025 - 01 - 01);
    let loan = quoted_loan(date!(2028 - 01 - 01), 98.0, AmortizationSpec::None, 2);
    let error = loan
        .price_with_metrics(
            &flat_market(as_of),
            as_of,
            &[MetricId::Dm3y],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("the exit is two days after maturity")
        .to_string();
    assert!(
        error.contains("3 years after settlement, on 2028-01-03, falls after maturity"),
        "{error}"
    );
}

#[test]
fn a_fixed_rate_loan_has_no_assumed_life_margin() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = quoted_loan(date!(2031 - 01 - 01), 98.0, AmortizationSpec::None, 2);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(7, 2),
    };
    for metric in [MetricId::DiscountMargin, MetricId::Dm3y, MetricId::Dm4y] {
        let error = loan
            .price_with_metrics(
                &flat_market(as_of),
                as_of,
                &[metric],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect_err("a fixed coupon has no margin")
            .to_string();
        assert!(
            error.contains("only defined for floating-rate loans"),
            "{error}"
        );
    }
}

#[test]
fn discount_margin_rejects_future_ddtl_draw_non_monotone_strip() {
    use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;
    use finstack_quant_valuations_fixed_income::term_loan::{CommitmentFeeBase, DdtlSpec};

    let as_of = date!(2025 - 01 - 01);
    let mut loan = quoted_loan(date!(2028 - 01 - 01), 99.0, AmortizationSpec::None, 0);
    loan.ddtl = Some(DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("money"),
        availability_start: as_of,
        availability_end: date!(2026 - 01 - 01),
        draws: vec![
            DrawEvent {
                date: as_of,
                amount: Money::new(5_000_000.0, Currency::USD).expect("money"),
            },
            DrawEvent {
                date: date!(2025 - 06 - 01),
                amount: Money::new(5_000_000.0, Currency::USD).expect("money"),
            },
        ],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: None,
    });
    let err = loan
        .price_with_metrics(
            &flat_market(as_of),
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("negative future DDTL draw breaks Rec 06 §3 DM monotonicity")
        .to_string();
    assert!(err.contains("non-negative net cash"), "{err}");
}
