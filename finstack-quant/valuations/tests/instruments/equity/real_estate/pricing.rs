//! Pricing tests for real estate assets.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
use finstack_quant_core::dates::{DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::real_estate::RealEstateFinancing;
use finstack_quant_valuations::instruments::equity::real_estate::{
    LeveredRealEstateEquity, RealEstateAsset, RealEstateValuationMethod,
};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_valuations_test_support::date::date;

fn build_flat_discount_curve(
    id: &str,
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> DiscountCurve {
    // Simple flat curve with exp(-r t) discount factors.
    let knots = [
        (0.0, 1.0),
        (1.0, (-rate).exp()),
        (5.0, (-rate * 5.0).exp()),
        (30.0, (-rate * 30.0).exp()),
    ];
    DiscountCurve::builder(id)
        .base_date(as_of)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve should build")
}

#[test]
fn test_real_estate_dcf_pricing() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-DCF"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0)])
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.08))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    let t1 = DayCount::Act365F
        .year_fraction(valuation_date, noi1, DayCountContext::default())
        .unwrap();
    let t2 = DayCount::Act365F
        .year_fraction(valuation_date, noi2, DayCountContext::default())
        .unwrap();
    let pv_flows = 100.0 / (1.0_f64 + 0.10).powf(t1) + 100.0 / (1.0_f64 + 0.10).powf(t2);
    let terminal_value = 100.0 / 0.08;
    let pv_terminal = terminal_value / (1.0_f64 + 0.10).powf(t2);
    let expected = pv_flows + pv_terminal;

    // Allow small tolerance for floating point differences
    assert!(
        (pv.amount() - expected).abs() < 0.01,
        "PV={} vs expected={}",
        pv.amount(),
        expected
    );
}

#[test]
fn test_real_estate_direct_cap_pricing() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-CAP"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::DirectCap)
        .noi_schedule(vec![(noi1, 120.0)])
        .cap_rate_opt(Some(0.06))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    let expected = 120.0 / 0.06;
    assert!((pv.amount() - expected).abs() < 1e-10);
}

#[test]
fn test_real_estate_direct_cap_uses_first_future_noi_when_not_stabilized() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-CAP-FIRST-NOI"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::DirectCap)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 200.0)])
        .cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");
    assert!((pv.amount() - (100.0 / 0.10)).abs() < 1e-10);
}

#[test]
fn test_real_estate_terminal_growth_applies_to_exit_value() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-DCF-TV-GROWTH"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.08))
        .terminal_growth_rate_opt(Some(0.02))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    let t1 = DayCount::Act365F
        .year_fraction(valuation_date, noi1, DayCountContext::default())
        .unwrap();
    let pv_flow = 100.0 / (1.0_f64 + 0.10).powf(t1);
    let terminal_value = (100.0 * 1.02) / 0.08;
    let pv_terminal = terminal_value / (1.0_f64 + 0.10).powf(t1);
    let expected = pv_flow + pv_terminal;
    assert!((pv.amount() - expected).abs() < 0.01);
}

/// DCF always discounts at the property `discount_rate`;
/// loading the named curve in the market context must not change the PV.
#[test]
fn test_real_estate_dcf_pv_identical_with_and_without_curve() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-DCF-CURVE"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.08))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let curve_rate = 0.05;
    let disc = build_flat_discount_curve("USD-OIS", valuation_date, curve_rate);
    let ctx_curve = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let ctx_bare = MarketContext::new();

    let pv_curve = asset.value(&ctx_curve, valuation_date).expect("npv");
    let pv_bare = asset.value(&ctx_bare, valuation_date).expect("npv");
    assert!(
        (pv_curve.amount() - pv_bare.amount()).abs() < 1e-9,
        "PV must not depend on curve presence: with={}, without={}",
        pv_curve.amount(),
        pv_bare.amount()
    );

    // And the discount_rate-based PV must reconstruct exactly.
    let t1 = DayCount::Act365F
        .year_fraction(valuation_date, noi1, DayCountContext::default())
        .unwrap();
    let pv_flow = 100.0 / (1.0_f64 + 0.10).powf(t1);
    let terminal_value = 100.0 / 0.08;
    let pv_terminal = terminal_value / (1.0_f64 + 0.10).powf(t1);
    let expected = pv_flow + pv_terminal;

    assert!((pv_bare.amount() - expected).abs() < 0.01);
}

#[test]
fn test_real_estate_value_uses_as_of_for_filtering_flows() {
    let as_of = date(2026, 6, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-ASOF"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0)])
        .discount_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, as_of).expect("npv");

    // NOI1 is before as_of and should be filtered out.
    let t2 = DayCount::Act365F
        .year_fraction(as_of, noi2, DayCountContext::default())
        .unwrap();
    let expected = 100.0 / (1.0_f64 + 0.10).powf(t2);
    assert!((pv.amount() - expected).abs() < 0.01);
}

#[test]
fn test_real_estate_appraisal_override() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-APPRAISAL"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .discount_rate_opt(Some(0.10))
        .appraisal_value_opt(Some(
            Money::new(1_500.0, Currency::USD).expect("valid money fixture"),
        ))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    assert_eq!(pv.amount(), 1_500.0);
}

#[test]
fn test_real_estate_custom_metrics_compute() {
    use finstack_quant_valuations::metrics::MetricId;

    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-METRICS"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let market = MarketContext::new();
    let as_of = valuation_date;

    let metrics = [
        MetricId::custom("real_estate::going_in_cap_rate"),
        MetricId::custom("real_estate::exit_cap_rate"),
        MetricId::custom("real_estate::unlevered_multiple"),
    ];
    let result = asset
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    assert!(
        result
            .measures
            .contains_key(&MetricId::custom("real_estate::going_in_cap_rate"))
    );
    assert!(
        result
            .measures
            .contains_key(&MetricId::custom("real_estate::exit_cap_rate"))
    );
    assert!(
        result
            .measures
            .contains_key(&MetricId::custom("real_estate::unlevered_multiple"))
    );
}

#[test]
fn test_real_estate_unlevered_metrics_include_acquisition_cost_line_items() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-METRICS-ACQ-COSTS"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .acquisition_costs(vec![
            Money::new(100.0, Currency::USD).expect("valid money fixture"),
        ])
        .discount_rate_opt(Some(0.0))
        .terminal_cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let market = MarketContext::new();
    let metrics = [
        MetricId::custom("real_estate::unlevered_multiple"),
        MetricId::custom("real_estate::unlevered_cash_on_cash_first"),
    ];
    let result = asset
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    let multiple = *result
        .measures
        .get(&MetricId::custom("real_estate::unlevered_multiple"))
        .expect("unlevered multiple present");
    let coc = *result
        .measures
        .get(&MetricId::custom(
            "real_estate::unlevered_cash_on_cash_first",
        ))
        .expect("cash-on-cash present");

    // Inflows: NOI_1 (100) + terminal sale (100/0.10 = 1000) = 1100
    // Outflow: purchase (1000) + acquisition line items (100) = 1100
    assert!((multiple - 1.0).abs() < 1e-10, "multiple={multiple}");

    // First-period cash-on-cash uses denominator purchase + acquisition total.
    assert!((coc - (100.0 / 1_100.0)).abs() < 1e-12, "coc={coc}");
}

#[test]
fn test_real_estate_terminal_only_sale_price_is_allowed() {
    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    // Sale happens before the first NOI date, so there are no flows on/before horizon.
    let sale_date = date(2025, 6, 1);

    let sale_price = Money::new(1_000.0, Currency::USD).expect("valid money fixture");
    let disposition_cost_decimal = 0.10; // 10%
    let disposition_costs = vec![Money::new(50.0, Currency::USD).expect("valid money fixture")];
    let net_sale = sale_price.amount() * (1.0 - disposition_cost_decimal) - 50.0;

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-TERMINAL-ONLY"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .discount_rate_opt(Some(0.10))
        .sale_date_opt(Some(sale_date))
        .sale_price_opt(Some(sale_price))
        .disposition_cost_decimal_opt(Some(disposition_cost_decimal))
        .disposition_costs(disposition_costs)
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let market = MarketContext::new(); // curve-free, uses discount_rate
    let pv = asset.value(&market, as_of).expect("npv");

    let t = DayCount::Act365F
        .year_fraction(as_of, sale_date, DayCountContext::default())
        .unwrap();
    let expected = net_sale / (1.0_f64 + 0.10).powf(t);

    assert!(
        (pv.amount() - expected).abs() < 0.01,
        "PV={} vs expected={}",
        pv.amount(),
        expected
    );
}

#[test]
fn test_real_estate_sensitivities_metrics_compute_and_have_expected_signs() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-SENS"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0)])
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.08))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let market = MarketContext::new(); // curve-free so discount_rate is used

    let metrics = [
        MetricId::custom("real_estate::cap_rate01"),
        MetricId::custom("real_estate::discount_rate01"),
    ];
    let result = asset
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    let cap_rate01 = *result
        .measures
        .get(&MetricId::custom("real_estate::cap_rate01"))
        .expect("cap-rate 01 present");
    let discount_rate01 = *result
        .measures
        .get(&MetricId::custom("real_estate::discount_rate01"))
        .expect("discount-rate 01 present");

    // Higher cap rates / discount rates should reduce value.
    assert!(cap_rate01 < 0.0, "cap-rate 01 should be negative");
    assert!(discount_rate01 < 0.0, "discount-rate 01 should be negative");
}

#[test]
fn test_levered_real_estate_equity_value_is_asset_minus_debt() {
    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-ASSET"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let loan = TermLoan::builder()
        .id("TL-RE-001".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(600.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(noi2)
        .rate(RateSpec::Fixed { rate: 0.05 }) // 5%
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
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .expect("loan build");

    let bond = Bond::example().unwrap();

    let levered = LeveredRealEstateEquity::builder()
        .id(InstrumentId::new("RE-EQ-L"))
        .currency(Currency::USD)
        .asset(asset.clone())
        .financing(vec![
            RealEstateFinancing::TermLoan(loan.clone()),
            RealEstateFinancing::Bond(bond.clone()),
        ])
        .attributes(Attributes::new())
        .build()
        .expect("levered build");

    let disc_ois = build_flat_discount_curve("USD-OIS", as_of, 0.05);
    let disc_tsy = build_flat_discount_curve("USD-TREASURY", as_of, 0.05);
    let market = MarketContext::new()
        .insert(disc_ois)
        .expect("insert market curve")
        .insert(disc_tsy)
        .expect("insert market curve");

    let pv_asset = asset.value(&market, as_of).expect("asset pv").amount();
    let pv_fin = loan.value(&market, as_of).expect("loan pv").amount()
        + bond.value(&market, as_of).expect("bond pv").amount();
    let pv_eq = levered.value(&market, as_of).expect("eq pv").amount();

    let diff = pv_eq - (pv_asset - pv_fin);
    assert!(
        // Money amounts may be rounded to currency minor units in different pricing paths.
        diff.abs() < 1e-2,
        "expected pv_eq == pv_asset - pv_financing (diff={diff}); pv_asset={pv_asset}, pv_fin={pv_fin}, pv_eq={pv_eq}"
    );

    // Rate risk is a currency amount per basis point, so a portfolio may scale
    // and total it like the financing instruments' own.
    use finstack_quant_valuations::metrics::{MetricAggregation, MetricId, ShockBasis};
    let result = levered
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("levered dv01");
    assert!(result.measures[&MetricId::Dv01].is_finite());
    let basis = levered
        .family()
        .metrics()
        .metric_basis_in_market(&MetricId::Dv01, &levered, &market)
        .expect("dv01 declares a basis");
    assert_eq!(basis.aggregation, MetricAggregation::NativeMoney);
    assert_ne!(basis.shock, ShockBasis::None);
}

fn financed_property() -> (LeveredRealEstateEquity, MarketContext) {
    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-ASSET-2"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 120.0), (noi2, 120.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let loan = TermLoan::builder()
        .id("TL-RE-002".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(700.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(noi2)
        .rate(RateSpec::Fixed { rate: 0.06 }) // 6%
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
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
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .expect("loan build");

    let levered = LeveredRealEstateEquity::builder()
        .id(InstrumentId::new("RE-EQ-L-2"))
        .currency(Currency::USD)
        .asset(asset)
        .financing(vec![RealEstateFinancing::TermLoan(loan)])
        .attributes(Attributes::new())
        .build()
        .expect("levered build");

    let market = MarketContext::new()
        .insert(build_flat_discount_curve("USD-OIS", as_of, 0.05))
        .expect("insert market curve");

    (levered, market)
}

#[test]
fn test_levered_real_estate_equity_custom_metrics_compute() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_valuations::metrics::MetricId;

    let (mut levered, market) = financed_property();
    let as_of = date(2025, 1, 1);
    levered.asset.acquisition_costs = vec![Money::from((10_i64, Currency::USD))];
    let metrics = [
        MetricId::custom("real_estate::levered_irr"),
        MetricId::custom("real_estate::equity_multiple"),
        MetricId::custom("real_estate::ltv"),
        MetricId::custom("real_estate::ltv_at_origination"),
        MetricId::custom("real_estate::dscr_min"),
        MetricId::custom("real_estate::dscr_min_interest_only"),
        MetricId::custom("real_estate::debt_payoff_at_exit"),
    ];

    let result = levered
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    for m in metrics {
        let v = *result.measures.get(&m).expect("metric present");
        assert!(v.is_finite(), "metric {} should be finite", m.as_str());
    }

    // The prospective return schedule still buys the property and draws debt.
    let schedule = levered
        .cashflow_schedule(&market, as_of)
        .expect("equity flows");
    let entry = schedule.get_flows().first().expect("entry");
    assert_eq!(entry.get_date(), as_of);
    assert_eq!(entry.get_amount().amount(), -1_000.0 - 10.0 + 700.0);
    let irr = result.measures["real_estate::levered_irr"];
    let annual_net = 120.0 - 700.0 * 0.06 * 365.0 / 360.0;
    let exit = annual_net + 1_200.0 - 700.0;
    let npv = -310.0 + annual_net / (1.0 + irr) + exit / (1.0 + irr).powi(2);
    assert!(npv.abs() < 0.01, "equity IRR leaves NPV {npv}");
}

#[test]
fn levered_carry_excludes_the_hypothetical_purchase_on_issue_and_subsequent_days() {
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::metrics::MetricId;

    let (mut levered, market) = financed_property();
    levered.asset.acquisition_costs = vec![Money::from((10_i64, Currency::USD))];
    let metrics = [
        MetricId::CarryTotal,
        MetricId::CouponIncome,
        MetricId::ThetaCarry,
    ];
    for day in [1, 2] {
        let start = date(2025, 1, day);
        let end = date(2025, 1, day + 1);
        let result = levered
            .price_with_metrics(&market, start, &metrics, PricingOptions::default())
            .expect("holding-period metrics");
        let mark_change = levered.value(&market, end).expect("closing mark").amount()
            - levered
                .value(&market, start)
                .expect("opening mark")
                .amount();
        assert_eq!(result.measures[&MetricId::CouponIncome], 0.0);
        assert_eq!(result.measures[&MetricId::ThetaCarry], 0.0);
        assert!((result.measures[&MetricId::CarryTotal] - mark_change).abs() < 1e-7);
    }
}

#[test]
fn levered_carry_and_theta_do_not_require_an_acquisition_price() {
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::metrics::MetricId;

    let (mut levered, market) = financed_property();
    let start = date(2025, 1, 2);
    let metrics = [MetricId::CarryTotal, MetricId::Theta];
    let price = |holding: &LeveredRealEstateEquity| {
        holding
            .price_with_metrics(&market, start, &metrics, PricingOptions::default())
            .expect("holding-period metrics")
    };
    let with_purchase = price(&levered);
    levered.asset.purchase_price = None;
    let without_purchase = price(&levered);
    for metric in metrics {
        assert_eq!(
            without_purchase.measures[&metric],
            with_purchase.measures[&metric]
        );
    }
}

#[test]
fn levered_period_cash_respects_distinct_property_and_loan_settlement_boundaries() {
    use finstack_quant_valuations::metrics::collect_period_cash;

    let (levered, market) = financed_property();
    let cash = |start, end| {
        collect_period_cash(&levered, &market, start, end, Currency::USD)
            .expect("holding-period cash")
    };
    let issue = date(2025, 1, 1);
    let funding = cash(date(2024, 12, 31), issue);
    assert_eq!(funding.total.amount(), 700.0);
    assert_eq!(funding.income.amount(), 0.0);
    assert_eq!(cash(issue, date(2025, 1, 2)).total.amount(), 0.0);

    // The loan coupon has settled at the close on January 1. Same-day NOI
    // remains in the property's mark until the following valuation.
    let payment = date(2026, 1, 1);
    let interest = 700.0 * 0.06 * 365.0 / 360.0;
    let coupon = cash(date(2025, 12, 31), payment);
    assert!((coupon.income.amount() + interest).abs() < 0.01);
    assert_eq!(coupon.total, coupon.income);
    let rent = cash(payment, date(2026, 1, 2));
    assert_eq!(rent.income.amount(), 120.0);
    assert_eq!(rent.total, rent.income);

    let redemption = cash(date(2026, 12, 31), date(2027, 1, 1));
    assert!((redemption.income.amount() + interest).abs() < 0.01);
    assert!((redemption.total.amount() + interest + 700.0).abs() < 0.01);
}

#[test]
fn test_levered_real_estate_sensitivities_metrics_compute() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-ASSET-SENS-L"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 120.0), (noi2, 120.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.09))
        .day_count(DayCount::Act365F)
        // Keep the asset curve ID distinct so the asset remains curve-free (discount_rate is used),
        // while the financing instruments can still use USD-OIS from the market.
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let loan = TermLoan::builder()
        .id("TL-RE-SENS".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(700.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(noi2)
        .rate(RateSpec::Fixed { rate: 0.06 }) // 6%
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
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .expect("loan build");

    let levered = LeveredRealEstateEquity::builder()
        .id(InstrumentId::new("RE-EQ-SENS-L"))
        .currency(Currency::USD)
        .asset(asset)
        .financing(vec![RealEstateFinancing::TermLoan(loan)])
        .attributes(Attributes::new())
        .build()
        .expect("levered build");

    // Provide USD-OIS for financing PV, but keep the asset curve absent (USD-RE-DISC not in market).
    let market = MarketContext::new()
        .insert(build_flat_discount_curve("USD-OIS", as_of, 0.05))
        .expect("insert market curve");

    let metrics = [
        MetricId::custom("real_estate::cap_rate01"),
        MetricId::custom("real_estate::discount_rate01"),
    ];
    let result = levered
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    for m in metrics {
        let v = *result.measures.get(&m).expect("metric present");
        assert!(v.is_finite(), "metric {} should be finite", m.as_str());
    }
}

fn build_mid_sale_dcf_asset() -> RealEstateAsset {
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);
    let noi3 = date(2028, 1, 1);

    RealEstateAsset::builder()
        .id(InstrumentId::new("RE-MID-SALE"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0), (noi3, 100.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .sale_date_opt(Some(noi2))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build")
}

/// With `sale_date` set mid-schedule, the cashflow schedule must not include
/// NOI after the sale, and terminal proceeds must land on `sale_date` —
/// matching the DCF PV horizon.
#[test]
fn test_real_estate_cashflow_schedule_truncates_at_sale_date() {
    use finstack_quant_cashflows::CashflowProvider;

    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let sale_date = date(2027, 1, 1);

    let asset = build_mid_sale_dcf_asset();
    let schedule = asset
        .cashflow_schedule(&MarketContext::new(), as_of)
        .expect("schedule");

    let flows = schedule.get_flows();
    let last_date = flows.iter().map(|cf| cf.get_date()).max().expect("flows");
    assert_eq!(
        last_date, sale_date,
        "no flows may occur after sale_date; got {last_date}"
    );
    assert_eq!(flows[0].get_date(), noi1);
    // At sale_date: NOI (100) + terminal proceeds (NOI_N / cap = 100/0.10 = 1000).
    let at_sale: f64 = flows
        .iter()
        .filter(|cf| cf.get_date() == sale_date)
        .map(|cf| cf.get_amount().amount())
        .sum();
    assert!(
        (at_sale - 1_100.0).abs() < 1e-9,
        "sale-date flows should be NOI + terminal proceeds, got {at_sale}"
    );
}

/// Unlevered return metrics must use the same holding period as the DCF PV:
/// NOI after `sale_date` is not received by the seller.
#[test]
fn test_real_estate_unlevered_metrics_truncate_at_sale_date() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let asset = build_mid_sale_dcf_asset();

    let metrics = [MetricId::custom("real_estate::unlevered_multiple")];
    let result = asset
        .price_with_metrics(
            &MarketContext::new(),
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    let multiple = *result
        .measures
        .get(&MetricId::custom("real_estate::unlevered_multiple"))
        .expect("unlevered multiple present");

    // Inflows: NOI1 (100) + NOI2 (100) + terminal (100/0.10 = 1000) = 1200.
    // Outflow: purchase (1000). NOI3 (post-sale) must be excluded.
    assert!(
        (multiple - 1.2).abs() < 1e-10,
        "multiple should exclude post-sale NOI, got {multiple}"
    );
}

/// The levered exit follows the asset's `sale_date` (the asset PV horizon),
/// not the last NOI date.
#[test]
fn test_levered_exit_defaults_to_asset_sale_date() {
    use finstack_quant_cashflows::CashflowProvider;

    let as_of = date(2025, 1, 1);
    let sale_date = date(2027, 1, 1);

    let levered = LeveredRealEstateEquity::builder()
        .id(InstrumentId::new("RE-EQ-MID-SALE"))
        .currency(Currency::USD)
        .asset(build_mid_sale_dcf_asset())
        .attributes(Attributes::new())
        .build()
        .expect("levered build");

    let schedule = levered
        .cashflow_schedule(&MarketContext::new(), as_of)
        .expect("equity schedule");
    let last_date = schedule
        .get_flows()
        .iter()
        .map(|cf| cf.get_date())
        .max()
        .expect("flows");
    assert_eq!(
        last_date, sale_date,
        "levered exit must default to asset sale_date"
    );
}

/// DSCR measures scheduled debt service only: the balloon principal repayment
/// at loan maturity must not crater `dscr_min`.
#[test]
fn test_dscr_min_excludes_balloon_principal_at_maturity() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-ASSET-DSCR"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 120.0), (noi2, 120.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    // Bullet loan maturing at the exit date: 700 notional repaid at noi2.
    let loan = TermLoan::builder()
        .id("TL-RE-DSCR".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(700.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(noi2)
        .rate(RateSpec::Fixed { rate: 0.06 }) // 6% => ~42/yr interest
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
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
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .expect("loan build");

    let levered = LeveredRealEstateEquity::builder()
        .id(InstrumentId::new("RE-EQ-DSCR"))
        .currency(Currency::USD)
        .asset(asset)
        .financing(vec![RealEstateFinancing::TermLoan(loan)])
        .attributes(Attributes::new())
        .build()
        .expect("levered build");

    let market = MarketContext::new()
        .insert(build_flat_discount_curve("USD-OIS", as_of, 0.05))
        .expect("insert market curve");

    let metrics = [MetricId::custom("real_estate::dscr_min")];
    let result = levered
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");

    let dscr = *result
        .measures
        .get(&MetricId::custom("real_estate::dscr_min"))
        .expect("dscr_min present");

    // NOI 120 vs ~42-44 annual interest => DSCR well above 1. If the 700
    // balloon were counted as debt service, DSCR would be ~120/742 ≈ 0.16.
    assert!(
        dscr > 1.5,
        "dscr_min must exclude the balloon principal; got {dscr}"
    );
}

#[test]
fn test_real_estate_validate_rejects_bad_cost_inputs() {
    let noi1 = date(2026, 1, 1);

    let base = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-VALIDATE-COSTS"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 100.0)])
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let mut negative_line_item = base.clone();
    negative_line_item.acquisition_costs =
        vec![Money::new(-10.0, Currency::USD).expect("valid money fixture")];
    assert!(negative_line_item.validate().is_err());

    let mut negative_disposition = base.clone();
    negative_disposition.disposition_costs =
        vec![Money::new(-10.0, Currency::USD).expect("valid money fixture")];
    assert!(negative_disposition.validate().is_err());

    let mut nan_stabilized = base;
    nan_stabilized.stabilized_noi = Some(f64::NAN);
    assert!(nan_stabilized.validate().is_err());
}

/// DirectCap with an appraisal override no longer requires `cap_rate` —
/// pricing short-circuits to the appraisal, matching the DCF exemption.
#[test]
fn test_real_estate_direct_cap_appraisal_without_cap_rate() {
    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-CAP-APPRAISAL"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::DirectCap)
        .noi_schedule(vec![(noi1, 100.0)])
        .appraisal_value_opt(Some(
            Money::new(1_500.0, Currency::USD).expect("valid money fixture"),
        ))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("appraisal-only DirectCap should build");

    let pv = asset.value(&MarketContext::new(), as_of).expect("npv");
    assert_eq!(pv.amount(), 1_500.0);
}

/// `real_estate::cap_rate01` is the PV change per 1bp cap-rate move.
///
/// Reference: DirectCap value is `NOI / cap`, so the per-bp sensitivity is
/// `-NOI / cap² × 1e-4`. The metric is a central difference over ±1bp, whose
/// truncation error is `(h / cap)² ≈ 2.8e-6` relative at cap = 6%; 1e-5
/// relative covers it.
#[test]
fn cap_rate01_matches_direct_cap_closed_form() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let noi = 1_000_000.0;
    let cap = 0.06;
    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-CAP01"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::DirectCap)
        .noi_schedule(vec![(date(2026, 1, 1), noi)])
        .cap_rate_opt(Some(cap))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");

    let key = MetricId::custom("real_estate::cap_rate01");
    let result = asset
        .price_with_metrics(
            &MarketContext::new(),
            as_of,
            std::slice::from_ref(&key),
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("price_with_metrics");
    let cap_rate01 = *result.measures.get(&key).expect("cap-rate 01 present");

    let expected = -noi / (cap * cap) * 1e-4;
    assert!(
        ((cap_rate01 - expected) / expected).abs() < 1e-5,
        "cap_rate01={cap_rate01} vs closed form {expected}"
    );
}

/// `real_estate::cap_rate01` is not applicable (a validation error, not 0) for a
/// DCF asset whose value does not depend on a cap rate: an explicit
/// `sale_price` or no `terminal_cap_rate`. The metric rejected these
/// configurations before the per-bp rename too.
#[test]
fn cap_rate01_errors_for_dcf_without_cap_rate_dependence() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let base = || {
        RealEstateAsset::builder()
            .id(InstrumentId::new("RE-CAP01-NA"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .noi_schedule(vec![(date(2026, 1, 1), 100.0), (date(2027, 1, 1), 100.0)])
            .discount_rate_opt(Some(0.10))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
    };
    let with_sale_price = base()
        .terminal_cap_rate_opt(Some(0.08))
        .sale_date_opt(Some(date(2027, 1, 1)))
        .sale_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .build()
        .expect("asset build");
    let without_terminal_cap = base().build().expect("asset build");

    let key = MetricId::custom("real_estate::cap_rate01");
    for asset in [with_sale_price, without_terminal_cap] {
        let err = asset
            .price_with_metrics(
                &MarketContext::new(),
                as_of,
                std::slice::from_ref(&key),
                finstack_quant_valuations::instruments::PricingOptions::default(),
            )
            .expect_err("cap_rate01 must reject a DCF asset without cap-rate dependence");
        assert!(
            err.to_string()
                .contains("real_estate::cap_rate01: not applicable"),
            "unexpected error: {err}"
        );
    }
}

/// Financing PV does not depend on the property discount rate, so the levered
/// equity's `discount_rate01` equals the underlying asset's.
#[test]
fn levered_discount_rate01_equals_asset_discount_rate01() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let noi2 = date(2027, 1, 1);
    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-DR01"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(date(2026, 1, 1), 100.0), (noi2, 100.0)])
        .purchase_price_opt(Some(Money::new(1_000.0, Currency::USD).expect("money")))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.08))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");
    let loan = Bond::fixed(
        "RE-DR01-LOAN",
        Money::new(500.0, Currency::USD).expect("money"),
        finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture"),
        as_of,
        noi2,
        StubKind::None,
        "USD-OIS",
    )
    .expect("bond build");
    let levered = LeveredRealEstateEquity::builder()
        .id(InstrumentId::new("RE-DR01-L"))
        .currency(Currency::USD)
        .asset(asset.clone())
        .financing(vec![RealEstateFinancing::Bond(loan)])
        .attributes(Attributes::new())
        .build()
        .expect("levered build");
    let market = MarketContext::new()
        .insert(build_flat_discount_curve("USD-OIS", as_of, 0.05))
        .expect("insert market curve");

    let key = MetricId::custom("real_estate::discount_rate01");
    let options = finstack_quant_valuations::instruments::PricingOptions::default;
    let asset_dr01 = *asset
        .price_with_metrics(&market, as_of, std::slice::from_ref(&key), options())
        .expect("asset metrics")
        .measures
        .get(&key)
        .expect("asset discount-rate 01");
    let levered_dr01 = *levered
        .price_with_metrics(&market, as_of, std::slice::from_ref(&key), options())
        .expect("levered metrics")
        .measures
        .get(&key)
        .expect("levered discount-rate 01");

    assert!(asset_dr01 < 0.0);
    assert!(
        (levered_dr01 - asset_dr01).abs() < 1e-9 * asset_dr01.abs(),
        "levered {levered_dr01} vs asset {asset_dr01}"
    );
}

#[test]
fn retired_real_estate_sensitivity_keys_are_not_registered() {
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-RETIRED"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::DirectCap)
        .noi_schedule(vec![(date(2026, 1, 1), 100.0)])
        .cap_rate_opt(Some(0.06))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");
    for retired in [
        "real_estate::cap_rate_sensitivity",      // schema-rejection-test
        "real_estate::discount_rate_sensitivity", // schema-rejection-test
    ] {
        let result = asset.price_with_metrics(
            &MarketContext::new(),
            as_of,
            &[MetricId::custom(retired)],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        );
        assert!(result.is_err(), "{retired} must not be a registered metric");
    }
}
