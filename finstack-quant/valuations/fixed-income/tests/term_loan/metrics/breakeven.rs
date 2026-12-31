//! Carry and breakeven of a quoted loan.

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MetricPricingOverrides,
};
use finstack_quant_valuations_core::instruments::{
    BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use time::macros::date;

/// A loan that pays nothing until USD 10m in four years, quoted at 95 on a
/// flat 0% curve. Its spread accrues it to `95^(t/T)`, so with 1,461 days to
/// maturity and 1,096 left after a year:
///
/// - carry is `100 x (0.95^(1096/1461) - 0.95)` percent of face;
/// - the spread is `z/2 = 0.95^(-365/2922) - 1` on the semiannual basis, and the
///   curve shift that takes the horizon price back to 95 is
///   `2 ln(0.95^(-365/2192) - z/2)`, 42.9502 bp continuous.
#[test]
fn quoted_loan_breakeven_holds_the_spread_the_quote_implies() {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-ZERO".into())
        .currency(Currency::USD)
        .notional_limit(Money::from((10_000_000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(date!(2029 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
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
        .expect("loan");
    loan.settlement_days = 0;
    loan.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);
    loan.metric_pricing_overrides = MetricPricingOverrides::default()
        .with_theta_period(Tenor::annual())
        .with_breakeven_config(BreakevenConfig {
            target: BreakevenTarget::ZSpread,
            mode: BreakevenMode::Iterative,
        });
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("curve"))
        .expect("market");
    let result = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CarryTotal, MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect("breakeven");
    let (carry, breakeven) = (
        result.get_measures()["carry_total"],
        result.get_measures()["breakeven"],
    );
    assert!((carry - 122521.544234).abs() < 1e-2, "carry={carry}");
    assert!(
        (breakeven - 42.950_202_839_751).abs() < 1e-5,
        "breakeven={breakeven}"
    );
}
