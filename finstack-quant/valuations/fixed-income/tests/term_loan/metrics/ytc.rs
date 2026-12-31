//! Yield to call tests.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

#[test]
fn test_ytc_uses_quoted_clean_price_pct_when_present() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-YTC-QUOTE".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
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

    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2027 - 01 - 01),
            price_pct_of_par: 101.0,
            call_type: LoanCallType::Hard,
        }],
    });

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let base = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytc],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytc_base = *base.get_measures().get("ytc").unwrap();
    assert!(
        ytc_base.is_finite() && ytc_base > 0.0,
        "Expected positive finite YTC before quoting, got {ytc_base}"
    );

    loan.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);
    let quoted = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytc],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytc_quoted = *quoted.get_measures().get("ytc").unwrap();

    assert!(
        ytc_quoted > ytc_base,
        "Lower quoted clean price should increase YTC: base={ytc_base}, quoted={ytc_quoted}"
    );
}
