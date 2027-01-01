//! Pricing tests for real estate assets.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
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
    DiscountCurve::flat(id, as_of, rate, DayCount::Act365F).expect("flat curve")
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    // Independent annual USD DCF at 10%, year-one income 100,
    // year-two income and terminal proceeds 1,350.
    let expected = 1_206.611_570_247_933_7;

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
        .stabilized_noi_opt(Some(120.0))
        .cap_rate_opt(Some(0.06))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    let expected = 2_000.0; // 120 stabilized NOI at a 6% cap rate.
    assert!((pv.amount() - expected).abs() < 1e-10);
}

#[test]
fn test_real_estate_direct_cap_rejects_missing_stabilized_noi() {
    let valuation_date = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let noi2 = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-CAP-NO-STABILIZED"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::DirectCap)
        .noi_schedule(vec![(noi1, 100.0), (noi2, 200.0)])
        .cap_rate_opt(Some(0.10))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let err = asset
        .value(&ctx, valuation_date)
        .expect_err("DirectCap without stabilized_noi must error");
    assert!(
        err.to_string().contains("stabilized_noi"),
        "unexpected error: {err}"
    );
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
        .terminal_noi_opt(Some(Money::from((102_i64, Currency::USD))))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let ctx = MarketContext::new();
    let pv = asset.value(&ctx, valuation_date).expect("npv");

    // One year at 10% on USD 100 income and USD 1,275 exit
    // proceeds from next year's USD 102 NOI capitalized at 8%.
    let expected = 1_250.0;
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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

    // One year at 10% on USD 100 income plus USD 1,250 exit proceeds.
    let expected = 1_227.272_727_272_727_3;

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
    let expected = 94.565_214_498_865_59; // USD 100 at 10% for 214 ACT/365F days.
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
            .get_measures()
            .contains_key(&MetricId::custom("real_estate::going_in_cap_rate"))
    );
    assert!(
        result
            .get_measures()
            .contains_key(&MetricId::custom("real_estate::exit_cap_rate"))
    );
    assert!(
        result
            .get_measures()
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
        .get_measures()
        .get(&MetricId::custom("real_estate::unlevered_multiple"))
        .expect("unlevered multiple present");
    let coc = *result
        .get_measures()
        .get(&MetricId::custom(
            "real_estate::unlevered_cash_on_cash_first",
        ))
        .expect("cash-on-cash present");

    // Inflows: NOI_1 (100) + terminal sale (100/0.10 = 1000) = 1100
    // Outflow: purchase (1000) + acquisition line items (100) = 1100
    assert!((multiple - 1.0).abs() < 1e-10, "multiple={multiple}");

    // First-period cash-on-cash uses denominator purchase + acquisition total.
    assert!((coc - 0.090_909_090_909_090_91).abs() < 1e-12, "coc={coc}");
}

/// A capex dated between NOI receipts gives the unlevered stream three sign
/// changes (`-, +, -, +, +, +, +`). It has one root, and the IRR returns it
/// instead of rejecting the stream.
///
/// Net flows: -4,000,000 on 2025-01-15; +185,000 on 2026-01-01; -52,000 on
/// 2026-06-01; +199,000 on 2027-01-01; +204,000 on 2028-01-01 (235,000 NOI
/// less 31,000 capex); +255,000 on 2029-01-01; and 265,000 NOI plus a sale of
/// 265,000 / 0.055 on 2030-01-01. A 60-digit Python Decimal scan of the
/// ACT/365F NPV over log1p(r) in [-20, 20], bisecting every sign change,
/// finds the single root 0.086727090866216074.
#[test]
fn test_real_estate_unlevered_irr_with_capex_between_noi_dates() {
    use finstack_quant_valuations::metrics::MetricId;

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-IRR-CAPEX"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![
            (date(2026, 1, 1), 185_000.0),
            (date(2027, 1, 1), 199_000.0),
            (date(2028, 1, 1), 235_000.0),
            (date(2029, 1, 1), 255_000.0),
            (date(2030, 1, 1), 265_000.0),
        ])
        .capex_schedule_opt(Some(vec![
            (date(2026, 6, 1), 52_000.0),
            (date(2028, 1, 1), 31_000.0),
        ]))
        .purchase_price_opt(Some(
            Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.08))
        .terminal_cap_rate_opt(Some(0.055))
        .terminal_noi_opt(Some(Money::from((265_000_i64, Currency::USD))))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let irr_id = MetricId::custom("real_estate::unlevered_irr");
    let result = asset
        .price_with_metrics(
            &MarketContext::new(),
            date(2025, 1, 15),
            std::slice::from_ref(&irr_id),
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("multi-sign-change stream has an IRR");
    let irr = *result.get_measures().get(&irr_id).expect("IRR present");
    assert!((irr - 0.086_727_090_866_216_07).abs() < 1e-10, "irr={irr}");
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

    // USD 850 after disposition costs, discounted 151 ACT/365F days at 10%.
    let expected = 817.136_911_095_932_1;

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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
        .get_measures()
        .get(&MetricId::custom("real_estate::cap_rate01"))
        .expect("cap-rate 01 present");
    let discount_rate01 = *result
        .get_measures()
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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

    // QuantLib 1.43 date rolls with a 5% continuous ACT/365F curve:
    // 8 quarterly loan cashflows and 19 Treasury coupons plus redemptions.
    // The property pays USD 100 and USD 1,100 discounted annually at 10%.
    // Keep the one-cent currency precision budget on each leg and the net.
    let pv_asset = asset.value(&market, as_of).expect("asset pv").amount();
    let pv_eq = levered.value(&market, as_of).expect("eq pv").amount();
    assert!((pv_asset - 1_000.0).abs() < 0.01);
    assert!((loan.value(&market, as_of).unwrap().amount() - 600.431_972_636_674_2).abs() < 0.01);
    assert!((bond.value(&market, as_of).unwrap().amount() - 960_837.915_311_227_6).abs() < 0.01);
    assert!(
        (pv_eq + 960_438.347_283_864_3).abs() < 0.01,
        "equity PV {pv_eq}"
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
    assert!(result.get_measures()[&MetricId::Dv01].is_finite());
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
        .terminal_noi_opt(Some(Money::from((120_i64, Currency::USD))))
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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        }) // 6%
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
        let v = *result.get_measures().get(&m).expect("metric present");
        assert!(v.is_finite(), "metric {} should be finite", m.as_str());
    }

    // The prospective return schedule still buys the property and draws debt.
    let schedule = levered
        .cashflow_schedule(&market, as_of)
        .expect("equity flows");
    let entry = schedule.get_flows().first().expect("entry");
    assert_eq!(entry.get_date(), as_of);
    assert_eq!(entry.get_amount().amount(), -310.0);
    // Positive annual IRR root for USD (-310, 77.416667, 577.416667).
    // A 1e-5 yield error corresponds to less than the USD 0.01 NPV budget.
    let irr = result.get_measures()["real_estate::levered_irr"];
    assert!(
        (irr - 0.495_349_383_537_430_1).abs() < 1e-5,
        "equity IRR {irr}"
    );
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
    // One-day roll in USD, using 10% annual property discounting
    // and 5% continuous financing on the two annual debt payments.
    for (day, mark_change) in [(1, 0.215_790_478_124_745_28), (2, 0.215_858_951_610_471_2)] {
        let start = date(2025, 1, day);
        let result = levered
            .price_with_metrics(&market, start, &metrics, PricingOptions::default())
            .expect("holding-period metrics");
        assert_eq!(result.get_measures()[&MetricId::CouponIncome], 0.0);
        assert_eq!(result.get_measures()[&MetricId::ThetaCarry], 0.0);
        assert!((result.get_measures()[&MetricId::CarryTotal] - mark_change).abs() < 1e-7);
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
            without_purchase.get_measures()[&metric],
            with_purchase.get_measures()[&metric]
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
    let interest = 42.583_333_333_333_336; // 365 ACT/360 days at 6% on USD 700.
    let coupon = cash(date(2025, 12, 31), payment);
    assert!((coupon.income.amount() + interest).abs() < 0.01);
    assert_eq!(coupon.total, coupon.income);
    let rent = cash(payment, date(2026, 1, 2));
    assert_eq!(rent.income.amount(), 120.0);
    assert_eq!(rent.total, rent.income);

    let redemption = cash(date(2026, 12, 31), date(2027, 1, 1));
    assert!((redemption.income.amount() + interest).abs() < 0.01);
    assert!((redemption.total.amount() + 742.583_333_333_333_4).abs() < 0.01);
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        }) // 6%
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
        let v = *result.get_measures().get(&m).expect("metric present");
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
    let mut at_sale: Vec<_> = flows
        .iter()
        .filter(|cf| cf.get_date() == sale_date)
        .map(|cf| cf.get_amount().amount())
        .collect();
    at_sale.sort_by(f64::total_cmp);
    assert_eq!(at_sale, [100.0, 1_000.0]);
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
        .get_measures()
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
        .terminal_noi_opt(Some(Money::from((120_i64, Currency::USD))))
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
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        }) // 6% => ~42/yr interest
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
        .get_measures()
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
        .stabilized_noi_opt(Some(noi))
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
    let cap_rate01 = *result
        .get_measures()
        .get(&key)
        .expect("cap-rate 01 present");

    let expected = -27_777.777_777_777_777; // USD per bp.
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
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
        .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");
    let loan = {
    let __issue = as_of;
    let __maturity = noi2;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("RE-DR01-LOAN".into())
            .notional(Money::new(500.0, Currency::USD).expect("money"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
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
        .get_measures()
        .get(&key)
        .expect("asset discount-rate 01");
    let levered_dr01 = *levered
        .price_with_metrics(&market, as_of, std::slice::from_ref(&key), options())
        .expect("levered metrics")
        .get_measures()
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
        .stabilized_noi_opt(Some(100.0))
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

#[test]
fn levered_exit_date_prepayment_sweep_is_not_double_counted() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::{
        CashSweepEvent, TermLoanCovenantEvents,
    };

    let as_of = date(2025, 1, 1);
    let exit = date(2027, 1, 1);
    let (mut levered, market) = financed_property();
    let RealEstateFinancing::TermLoan(ref mut loan) = levered.financing[0] else {
        panic!("expected term loan financing");
    };
    loan.covenants = Some(TermLoanCovenantEvents {
        cash_sweeps: vec![CashSweepEvent {
            date: exit,
            amount: Money::new(200.0, Currency::USD).expect("valid money fixture"),
        }],
        ..Default::default()
    });

    // Confirm the underlying loan actually emits a CFKind::PrePayment on exit.
    let loan_schedule = loan
        .cashflow_schedule(&market, as_of)
        .expect("loan schedule");
    assert!(
        loan_schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_date() == exit && cf.get_kind() == CFKind::PrePayment),
        "expected exit-date PrePayment cashflow from loan sweep"
    );

    let payoff = levered
        .financing_payoff_at_exit(&market, as_of)
        .expect("payoff at exit");
    assert!(
        (payoff.amount() - 742.583_333_333_333_4).abs() < 1e-6,
        "payoff={}",
        payoff.amount()
    );

    let equity_schedule = levered
        .cashflow_schedule(&market, as_of)
        .expect("equity schedule");
    let exit_total: f64 = equity_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == exit)
        .map(|cf| cf.get_amount().amount())
        .sum();
    // Offline reference: NOI 120 + sale 1200 - coupon (700 * 0.06 * 365/360) - opening payoff 700.
    // Before the fix, the USD 200 exit-date sweep reduced this to 377.41666666666674.
    let expected_exit = 577.416_666_666_666_7;
    assert!(
        (exit_total - expected_exit).abs() < 0.01,
        "exit cashflow {exit_total} vs expected {expected_exit}"
    );
}

#[test]
fn levered_exit_date_revolver_draw_and_repayment_do_not_distort_exit_flow() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
    };

    let as_of = date(2025, 1, 1);
    let noi1 = date(2026, 1, 1);
    let exit = date(2027, 1, 1);

    let asset = RealEstateAsset::builder()
        .id(InstrumentId::new("RE-ASSET-REV-EXIT"))
        .currency(Currency::USD)
        .valuation_method(RealEstateValuationMethod::Dcf)
        .noi_schedule(vec![(noi1, 120.0), (exit, 120.0)])
        .purchase_price_opt(Some(
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .discount_rate_opt(Some(0.10))
        .terminal_cap_rate_opt(Some(0.10))
        .terminal_noi_opt(Some(Money::from((120_i64, Currency::USD))))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("asset build");
    let market = MarketContext::new()
        .insert(build_flat_discount_curve("USD-OIS", as_of, 0.05))
        .expect("insert market curve");

    for (is_draw, amount, expected_signed_amount) in [(false, 200.0, 200.0), (true, 150.0, -150.0)]
    {
        let facility = RevolvingCredit::builder()
            .id("RC-RE-EXIT".into())
            .commitment(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(500.0, Currency::USD).expect("valid money fixture"))
            .issue_date(as_of)
            .maturity(exit)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::annual())
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .stub(StubKind::None)
            .business_day_convention(BusinessDayConvention::Unadjusted)
            .calendar_id_opt(None)
            .fees(RevolvingCreditFees::flat(0.0, 0.0, 0.0).expect("zero fees"))
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
                date: exit,
                amount: Money::new(amount, Currency::USD).expect("valid money fixture"),
                is_draw,
            }]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .expect("revolver build");

        let rev_schedule = facility
            .cashflow_schedule(&market, as_of)
            .expect("revolver schedule");
        assert!(
            rev_schedule.get_flows().iter().any(|cf| {
                cf.get_date() == exit
                    && cf.get_kind() == CFKind::Notional
                    && (cf.get_amount().amount() - expected_signed_amount).abs() < 1e-9
            }),
            "expected exit-date notional flow {expected_signed_amount} from revolver"
        );

        let levered = LeveredRealEstateEquity::builder()
            .id(InstrumentId::new("RE-EQ-REV-EXIT"))
            .currency(Currency::USD)
            .asset(asset.clone())
            .financing(vec![RealEstateFinancing::RevolvingCredit(facility)])
            .attributes(Attributes::new())
            .build()
            .expect("levered build");

        let payoff = levered
            .financing_payoff_at_exit(&market, as_of)
            .expect("payoff at exit");
        assert!(
            (payoff.amount() - 530.416_666_666_666_6).abs() < 1e-6,
            "payoff={}",
            payoff.amount()
        );

        let equity_schedule = levered
            .cashflow_schedule(&market, as_of)
            .expect("equity schedule");
        let exit_total: f64 = equity_schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() == exit)
            .map(|cf| cf.get_amount().amount())
            .sum();
        // Offline reference: NOI 120 + sale 1200 - coupon (500 * 0.06 * 365/360) - opening payoff 500.
        let expected_exit = 789.583_333_333_333_3;
        assert!(
            (exit_total - expected_exit).abs() < 0.01,
            "event {expected_signed_amount}: exit cashflow {exit_total} vs expected {expected_exit}"
        );
    }
}
