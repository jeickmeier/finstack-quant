//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{CouponType, FloatingRateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use rust_decimal::Decimal;
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

fn build_simple_term_loan(as_of: Date, maturity: Date) -> TermLoan {
    TermLoan::builder()
        .id("TL-METRICS".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        }) // 6%
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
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
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap()
}

#[test]
fn test_term_loan_yields_with_callability() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2029 - 01 - 01); // 4Y
    let mut loan = build_simple_term_loan(as_of, maturity);

    // Add first call at 2027-01-01 at 101% of outstanding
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

    // Compute YTM, YTC, YTW
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Ytw, MetricId::Ytc],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = *result.get_measures().get("ytm").unwrap();
    let ytc = *result.get_measures().get("ytc").unwrap();
    let ytw = *result.get_measures().get("ytw").unwrap();

    // Independent ACT/360 XIRRs on the settlement value from a daily ACT/365F
    // Ho-Lee rollback starting at `as_of` (1,461 steps). The 2027 call at 101 is worst.
    assert!((ytm - 0.055_335_351_620).abs() < 1e-9, "{ytm}");
    assert!((ytc - 0.055_227_268_702).abs() < 1e-9, "{ytc}");
    assert!((ytw - 0.055_227_268_702).abs() < 1e-9, "{ytw}");
}

#[test]
fn test_term_loan_yields_to_horizons() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2029 - 01 - 01); // 4Y
    let loan = build_simple_term_loan(as_of, maturity);

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // A four-year horizon from settlement is two days past maturity.
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Yt2y, MetricId::Yt3y],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = *result.get_measures().get("ytm").unwrap();
    let yt2y = *result.get_measures().get("yt2y").unwrap();
    let yt3y = *result.get_measures().get("yt3y").unwrap();

    // Independent ACT/360 cashflow IRRs from Jan 3 settlement on
    // the 5% continuous curve, redeeming at par plus two days of accrued
    // interest on Jan 3 two and three years later.
    assert!((yt2y - 0.042_823_850_846).abs() < 1e-9, "{yt2y}");
    assert!((yt3y - 0.048_455_977_298).abs() < 1e-9, "{yt3y}");
    assert!((ytm - 0.051_271_096_376).abs() < 1e-9, "{ytm}");
}

#[test]
fn horizon_yields_use_quoted_clean_price_pct() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");

    let yield_at = |clean_price: f64| {
        let mut loan = build_simple_term_loan(as_of, maturity);
        loan.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_price);
        let result = loan
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Yt2y],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("quoted horizon yield");
        *result.get_measures().get("yt2y").expect("yt2y")
    };

    let near_par = yield_at(99.0);
    let discounted = yield_at(80.0);
    assert!(
        discounted > near_par,
        "a lower purchase price must increase the horizon yield: 80={discounted}, 99={near_par}"
    );
}

/// End-to-end floating-rate term loan yield and discount margin test.
///
/// Builds a floating-rate (SOFR + 250bp) term loan with a flat forward curve,
/// prices it, then verifies YTM and Discount Margin are both computed and
/// internally consistent.
#[test]
fn test_floating_rate_term_loan_yield_and_dm() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2028 - 01 - 01); // 3Y

    // Build floating-rate loan: SOFR + 250bp
    let loan = TermLoan::builder()
        .id("TL-FLOAT-DM".into())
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
            fixing_calendar_id: None,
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
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .expect("floating loan construction should succeed");
    let mut loan = loan;
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);

    // Market: flat SOFR = 4.5%, flat discount = 5%
    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let fwd_curve = ForwardCurve::flat(
        "USD-SOFR",
        as_of,
        0.045,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    // Act: compute PV, YTM, and Discount Margin
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing should succeed");

    let pv = result.value.amount();
    let ytm = *result.get_measures().get("ytm").unwrap();
    let dm = *result.get_measures().get("discount_margin").unwrap();

    // Sanity: PV should be positive and in the right ballpark
    assert!(
        pv > 0.0 && pv < 15_000_000.0,
        "PV = {pv} should be reasonable"
    );

    // YTM should be positive and reflect the SOFR + spread
    assert!(
        ytm.is_finite() && ytm > 0.0,
        "YTM = {ytm} should be finite and positive"
    );

    // Discount margin should be finite
    assert!(dm.is_finite(), "Discount margin = {dm} should be finite");

    // For a par-ish loan, DM should be in the neighborhood of the spread (250bp = 0.025).
    // We allow a band of ~300bp because DM depends on the discount/forward curves,
    // but anything beyond that signals a regression.
    assert!(
        dm.abs() < 0.03,
        "Discount margin = {dm} should be within reasonable range (< 300bp)"
    );
}
