//! The pricer registry over built-in instruments: parity with the trait
//! path, result-envelope preservation and custom registries.

use finstack_quant_core::market_data::context::MarketContext as Market;
use finstack_quant_valuations::instruments::Instrument as Priceable;
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingError,
};
use finstack_quant_valuations::results::ValuationDetails;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Linear discount factors anchored at `base_date`.
pub(super) fn flat_discount_curve(
    id: &str,
    base_date: finstack_quant_core::dates::Date,
) -> finstack_quant_core::market_data::term_structures::DiscountCurve {
    finstack_quant_core::market_data::term_structures::DiscountCurve::builder(id)
        .base_date(base_date)
        .knots([(0.0, 1.0), (10.0, 0.9)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve should build with valid test data")
}

/// Variant of [`flat_discount_curve`] with an opaque FX policy stamp.
fn flat_discount_curve_with_fx_policy(
    id: &str,
    base_date: finstack_quant_core::dates::Date,
    policy: &str,
) -> finstack_quant_core::market_data::term_structures::DiscountCurve {
    finstack_quant_core::market_data::term_structures::DiscountCurve::builder(id)
        .base_date(base_date)
        .knots([(0.0, 1.0), (10.0, 0.9)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .fx_policy(policy)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve should build with valid test data")
}

/// Multi-knot log-linear discount curve suitable for instruments that
/// require richer interpolation (e.g., structured credit).
fn multi_knot_discount_curve(
    id: &str,
    base_date: finstack_quant_core::dates::Date,
) -> finstack_quant_core::market_data::term_structures::DiscountCurve {
    finstack_quant_core::market_data::term_structures::DiscountCurve::builder(id)
        .base_date(base_date)
        .knots([
            (0.0, 1.0),
            (0.5, 0.975),
            (1.0, 0.95),
            (2.0, 0.90),
            (5.0, 0.82),
            (10.0, 0.70),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Multi-knot DiscountCurve should build with valid test data")
}

/// Minimal flat hazard curve anchored at `base_date`.
fn flat_hazard_curve(
    id: &str,
    base_date: finstack_quant_core::dates::Date,
) -> finstack_quant_core::market_data::term_structures::HazardCurve {
    finstack_quant_core::market_data::term_structures::HazardCurve::builder(id)
        .base_date(base_date)
        .recovery_rate(0.40)
        .knots([(10.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("HazardCurve should build with valid test data")
}

pub(super) fn fixed_test_bond() -> finstack_quant_valuations::instruments::fixed_income::bond::Bond
{
    {
    let __issue = time::macros::date!(2020 - 01 - 15);
    let __maturity = time::macros::date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id("US912828XG33".into())
            .notional(finstack_quant_core::money::Money::from((
            1_000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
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
            .discount_curve_id("USD-TREASURY".into())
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
    .expect("fixed test bond should build")
}

fn flat_vol_surface(id: &str, vol: f64) -> finstack_quant_core::market_data::surfaces::VolSurface {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [2.5, 3.0, 3.5, 4.0, 4.5];
    let mut builder = finstack_quant_core::market_data::surfaces::VolSurface::builder(id)
        .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
        .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in &expiries {
        builder = builder.row(&vec![vol; strikes.len()]);
    }
    builder.build().expect("vol surface should build in tests")
}

fn commodity_swaption_market(
    as_of: finstack_quant_core::dates::Date,
    flat_fwd: f64,
    vol: f64,
    rate: f64,
) -> finstack_quant_core::market_data::context::MarketContext {
    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (
                5.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 5.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let price_curve =
        finstack_quant_core::market_data::term_structures::PriceCurve::builder("NG-FORWARD")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, flat_fwd), (2.0, flat_fwd)])
            .build()
            .expect("price curve");

    finstack_quant_core::market_data::context::MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(flat_vol_surface("NG-VOL", vol))
}

// Offline USD references. The ten remaining USD 20 coupons and USD
// 1,000 redemption use USNY payment dates, linear discount factors
// (1.00 at issue of the curve, 0.90 at 10y) and ACT/365F times.
// DV01 is the symmetric change in value for a 1 bp zero-rate shift.
const BOND_PV: f64 = 1144.4706849315;
pub(super) const BOND_DV01: f64 = -0.528338270311;

fn check_discounting(result: &finstack_quant_valuations::results::ValuationResult) {
    assert!((result.value.amount() - BOND_PV).abs() < 1e-8);
    assert!((result.get_measures()["dv01"] - BOND_DV01).abs() < 1e-9);
}

struct RichBondPricer;

impl Pricer for RichBondPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Priceable,
        market: &Market,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<finstack_quant_valuations::results::ValuationResult, PricingError>
    {
        use finstack_quant_valuations::metrics::MetricId;
        // The extension supplies metadata only. Both model measures and
        // pricing come from the standard registry.
        let mut result = STANDARD
            .pricers()
            .price_with_metrics(
                instrument,
                ModelKey::Discounting,
                market,
                as_of,
                &[MetricId::Dv01, MetricId::Accrued],
                Default::default(),
            )?
            .with_details(finstack_quant_valuations::results::ValuationDetails::Fx(
                finstack_quant_valuations::results::FxValuationDetails {
                    fx_triangulated: Some(true),
                },
            ))
            .with_explanation(finstack_quant_core::explain::ExplanationTrace::new(
                "rich-pricer",
                1000,
            )?);
        result
            .meta
            .set_fx_policy_applied("pricer-fx-policy".into())
            .expect("valid policy");
        result.meta.set_parallel(true).expect("known parallel");
        result
            .meta
            .set_timestamp(time::OffsetDateTime::UNIX_EPOCH)
            .expect("timestamp");
        Ok(result)
    }
}

#[test]
fn metric_attachment_preserves_the_model_result_envelope() {
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    let instrument = fixed_test_bond();
    let market = Market::new()
        .insert(flat_discount_curve("USD-TREASURY", date!(2025 - 01 - 15)))
        .expect("insert market curve");
    let mut registry = PricerRegistry::new();
    registry
        .register(RichBondPricer)
        .expect("unique test pricer registration");
    let mut cfg = FinstackConfig::default();
    cfg = cfg
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");

    let result = registry
        .price_with_metrics(
            &instrument,
            ModelKey::Discounting,
            &market,
            date!(2025 - 01 - 15),
            &[finstack_quant_valuations::metrics::MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default().with_config(&cfg),
        )
        .expect("rich model result with metrics");

    assert_eq!(result.as_of, date!(2025 - 01 - 15));
    assert!(matches!(
        result.details,
        Some(finstack_quant_valuations::results::ValuationDetails::Fx(
            finstack_quant_valuations::results::FxValuationDetails {
                fx_triangulated: Some(true)
            }
        ))
    ));
    assert_eq!(
        result
            .explanation
            .as_ref()
            .map(|trace| trace.get_trace_type()),
        Some("rich-pricer")
    );
    assert_eq!(
        result.meta.get_fx_policy_applied(),
        Some("pricer-fx-policy")
    );
    assert_eq!(
        result.meta.get_timestamp(),
        Some(time::OffsetDateTime::UNIX_EPOCH)
    );
    assert_eq!(result.meta.get_version(), Some(env!("CARGO_PKG_VERSION")));
    assert!(
        result.meta.get_rounding_applied().is_none(),
        "requested rounding alone does not establish application"
    );
    check_discounting(&result);
    // The extra model measure is one 30/360 day of 4% annual interest.
    assert!((result.get_measures()["accrued"] - 0.11111111111111).abs() < 1e-12);
}

/// Default discounting path parity:
/// `Bond::price_with_metrics` (trait default, discount engine) and
/// `registry.price_with_metrics(..., ModelKey::Discounting, ..., finstack_quant_valuations::instruments::PricingOptions::default())` must
/// produce the same PV.
#[test]
fn bond_discounting_parity_instrument_vs_registry() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::instruments::Instrument;
    use time::macros::date;

    let as_of: Date = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let disc = flat_discount_curve("USD-TREASURY", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let registry = STANDARD.pricers();

    let trait_result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("trait price_with_metrics should succeed");

    let registry_result = registry
        .price_with_metrics(
            &bond,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("registry price_with_metrics should succeed");

    for result in [trait_result, registry_result] {
        assert!((result.value.amount() - BOND_PV).abs() < 1e-8);
    }
}

#[test]
fn commodity_swaption_default_model_matches_registry() {
    use finstack_quant_valuations::instruments::Instrument;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let swaption =
        finstack_quant_valuations::instruments::commodity::commodity_swaption::CommoditySwaption::example()
            .expect("example");
    let market = commodity_swaption_market(as_of, 3.75, 0.30, 0.05);
    let registry = STANDARD.pricers();

    let instrument_result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("instrument default-model path should succeed");
    let registry_result = registry
        .price_with_metrics(
            &swaption,
            ModelKey::Black76,
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("registry Black76 path should succeed");

    // Offline 60-digit Black-76 using erfc. The 151-day call has F=3.75, K=3.50
    // and twelve monthly weekends-only ModifiedFollowing discount weights totaling 11.414879387914.
    for result in [instrument_result, registry_result] {
        assert!((result.value.amount() - 48076.78506440094).abs() < 1e-9);
    }
}

#[test]
fn instrument_can_compose_custom_pricer_and_metric_registries() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations::metrics::{MetricId, MetricRegistry};
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("insert market curve");
    let (pricers, calls) =
        super::counted_registry(PricerKey::new(InstrumentType::Bond, ModelKey::Discounting));
    let mut metrics = MetricRegistry::new();
    metrics
        .register_metric(
            MetricId::Dv01,
            Arc::new(UnifiedDv01Calculator::new(
                Dv01CalculatorConfig::parallel_combined(),
            )),
            &[InstrumentType::Bond],
        )
        .expect("custom metric registration");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_metric_registry(Arc::new(metrics))
                .with_registry(Arc::new(pricers)),
        )
        .expect("custom pricer and metric registries should compose");

    check_discounting(&result);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        3,
        "base and both parallel repricings"
    );
}

#[test]
fn non_discounting_risk_only_does_not_stamp_unapplied_rounding() {
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let mut bond_with_credit = bond;
    bond_with_credit.credit_curve_id = Some(finstack_quant_core::types::CurveId::new(
        "USD-CREDIT".to_string(),
    ));

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("insert market curve")
        .insert(flat_hazard_curve("USD-CREDIT", as_of))
        .expect("insert market curve");
    let registry = STANDARD.pricers();

    let mut cfg = FinstackConfig::default();
    cfg = cfg
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");

    let result = registry
        .price_with_metrics(
            &bond_with_credit,
            ModelKey::HazardRate,
            &market,
            as_of,
            &[finstack_quant_valuations::metrics::MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default().with_config(&cfg),
        )
        .expect("hazard-rate pricing with config should succeed");

    assert!(
        result.meta.get_rounding_applied().is_none(),
        "requested rounding alone does not establish application"
    );
}

/// The standard structured credit fixture must price through both entry points.
#[test]
fn structured_credit_parity_instrument_vs_registry() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::instruments::Instrument;
    use time::macros::date;

    let as_of: Date = date!(2025 - 01 - 15);
    let clo = finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit::example()
        .expect("example");
    let disc = multi_knot_discount_curve("USD-OIS", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let registry = STANDARD.pricers();

    let trait_result = clo.price_with_metrics(
        &market,
        as_of,
        &[],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );
    let registry_result = registry.price_with_metrics(
        &clo,
        ModelKey::Discounting,
        &market,
        as_of,
        &[],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    let direct = trait_result.expect("direct structured credit valuation");
    let registered = registry_result.expect("registered structured credit valuation");
    assert_eq!(direct.value, registered.value);
}

#[test]
fn composite_reuses_leaf_results_only_within_one_request() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_valuations::instruments::composite::CompositeInstrument;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
    use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
    use time::macros::date;
    let (registry, calls) = super::counted_registry(PricerKey::new(
        InstrumentType::Equity,
        ModelKey::Discounting,
    ));
    let options = PricingOptions::default().with_registry(Arc::new(registry));
    let mut composite = CompositeInstrument::example().unwrap();
    let market = Market::new();
    let as_of = date!(2025 - 01 - 02);
    let result = composite
        .price_with_metrics(&market, as_of, &[], options.clone())
        .unwrap();
    let Some(ValuationDetails::Composite(detail)) = &result.details else {
        panic!("composite valuation expected");
    };
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(result.get_measures().is_empty());
    assert_eq!(detail.leg_results.len(), 2);
    assert_eq!(detail.leg_results[0].reporting_value.amount(), 100.0);
    assert_eq!(detail.leg_results[1].reporting_value.amount(), -90.0);
    assert_eq!(detail.leg_results[0].native_value.amount(), 100.0);
    *composite.spec.legs[0].instrument = InstrumentJson::Equity(
        Equity::new("COMPOSITE-LONG", "LONG", Currency::USD, 1.0, "USD")
            .with_quantity(1.0)
            .with_quoted_spot(120.0),
    );
    let detail = match composite
        .price_with_metrics(&market, as_of, &[], options)
        .unwrap()
        .details
    {
        Some(ValuationDetails::Composite(detail)) => detail,
        other => panic!("composite valuation expected, got {other:?}"),
    };
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(detail.leg_results.len(), 2);
    assert_eq!(detail.leg_results[0].reporting_value.amount(), 120.0);
    assert_eq!(detail.leg_results[1].reporting_value.amount(), -90.0);
}

#[test]
fn curve_policy_does_not_establish_applied_fx_for_non_fx_results() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;

    let as_of: Date = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let disc = flat_discount_curve_with_fx_policy("USD-TREASURY", as_of, "xccy_basis::USD/EUR");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let registry = STANDARD.pricers();

    let result = registry
        .price_with_metrics(
            &bond,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("registry price should succeed");

    assert_eq!(
        result.meta.get_fx_policy_applied(),
        None,
        "a discount curve stamp is not evidence of an FX conversion"
    );
}

#[test]
fn fx_policy_pricer_stamp_takes_precedence_over_curve_stamp() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;

    let as_of: Date = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let disc = flat_discount_curve_with_fx_policy("USD-TREASURY", as_of, "curve::xccy_basis");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let mut registry = PricerRegistry::new();
    registry
        .register(RichBondPricer)
        .expect("unique test pricer registration");
    let result = registry
        .price_with_metrics(
            &bond,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("registry pricing should succeed");

    assert_eq!(
        result.meta.get_fx_policy_applied(),
        Some("pricer-fx-policy"),
        "explicit pricer stamp must survive registry dispatch"
    );
    assert!(
        result.meta.get_parallel() == Some(true),
        "pricer execution metadata must survive stamping"
    );
}

#[test]
fn bond_hazard_rate_instrument_override_matches_registry() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::instruments::Instrument;
    use time::macros::date;

    let as_of: Date = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let disc = flat_discount_curve("USD-TREASURY", as_of);
    let hazard = flat_hazard_curve("USD-CREDIT", as_of);
    let mut bond_with_credit = bond;
    bond_with_credit.credit_curve_id = Some(finstack_quant_core::types::CurveId::new(
        "USD-CREDIT".to_string(),
    ));
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let registry = STANDARD.pricers();

    let instrument_result = bond_with_credit
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations::metrics::MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_model(ModelKey::HazardRate),
        )
        .expect("instrument override path should succeed");

    let registry_result = registry
        .price_with_metrics(
            &bond_with_credit,
            ModelKey::HazardRate,
            &market,
            as_of,
            &[finstack_quant_valuations::metrics::MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("registry hazard-rate path should succeed");

    // Analytical FRP reference. On the same linear discount factors,
    // survival-weighted USD 20 coupons and principal plus continuous
    // recovery of USD 400 at 2% intensity give USD 1,080.912367793.
    for result in [instrument_result, registry_result] {
        assert!((result.value.amount() - 1080.9123677927).abs() < 1e-8);
        assert!((result.get_measures()["dv01"] - (-0.488584659328)).abs() < 1e-9);
    }
}

#[test]
fn instrument_can_use_custom_registry_override() {
    use finstack_quant_valuations::instruments::Instrument;
    use std::sync::Arc;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("insert market curve");

    let default_result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations::metrics::MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("default pricing path should succeed");

    let (registry, calls) =
        super::counted_registry(PricerKey::new(InstrumentType::Bond, ModelKey::Discounting));

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations::metrics::MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_registry(Arc::new(registry)),
        )
        .expect("custom registry override should succeed");

    check_discounting(&default_result);
    check_discounting(&result);
    assert!(calls.load(Ordering::Relaxed) >= 1);
}

/// Input fixture for routing tests: a caller-supplied pricer whose result
/// does not depend on the market, so the values below can only come from it.
struct ConstantBondPricer {
    amount: f64,
    measures: Vec<(finstack_quant_valuations::metrics::MetricId, f64)>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl Pricer for ConstantBondPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Priceable,
        _market: &Market,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<finstack_quant_valuations::results::ValuationResult, PricingError>
    {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(
            finstack_quant_valuations::results::ValuationResult::stamped(
                instrument.id(),
                as_of,
                finstack_quant_core::money::Money::new(
                    self.amount,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("valid money fixture"),
            )
            .with_measures(self.measures.iter().cloned().collect())?,
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        _instrument: &dyn Priceable,
        _market: &Market,
        _as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok((self.amount, finstack_quant_core::currency::Currency::USD))
    }
}

/// A supplied registry must drive the metric repricings as well as the base
/// value. The constant pricer returns USD 990 for every market, so the base
/// value is 990 and the symmetric rate bump difference is exactly zero. The
/// standard pricer on the same inputs gives the non-zero `BOND_DV01`.
#[test]
fn custom_registry_values_distinguish_base_and_metric_repricing() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let market = Market::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("insert market curve");
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut registry = PricerRegistry::new();
    registry
        .register(ConstantBondPricer {
            amount: 990.0,
            measures: Vec::new(),
            calls: Arc::clone(&calls),
        })
        .expect("unique test pricer registration");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_registry(Arc::new(registry)),
        )
        .expect("custom registry override should succeed");

    assert_eq!(result.value.amount(), 990.0);
    assert_eq!(
        result.get_measures().get("dv01").copied(),
        Some(0.0),
        "custom registry must also drive metric repricing, not just base PV",
    );
    assert_eq!(
        calls.load(Ordering::Relaxed),
        3,
        "base and both parallel repricings"
    );
}

/// Measures the model result already carries are kept as the model reported
/// them: a requested metric the pricer supplied is not recomputed, and an
/// extra model measure survives metric attachment. The standard DV01 for
/// this bond is `BOND_DV01`, so 7.0 can only be the pricer's own value.
#[test]
fn metric_attachment_keeps_measures_supplied_by_the_model_result() {
    use finstack_quant_valuations::metrics::MetricId;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 15);
    let market = Market::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("insert market curve");
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut registry = PricerRegistry::new();
    registry
        .register(ConstantBondPricer {
            amount: 100.0,
            measures: vec![
                (MetricId::Dv01, 7.0),
                (MetricId::custom("model_measure"), 2.0),
            ],
            calls: Arc::clone(&calls),
        })
        .expect("unique test pricer registration");

    let result = registry
        .price_with_metrics(
            &fixed_test_bond(),
            ModelKey::Discounting,
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("model result with its own measures");

    assert_eq!(result.value.amount(), 100.0);
    assert_eq!(result.get_measures().get(&MetricId::Dv01), Some(&7.0));
    assert_eq!(
        result
            .get_measures()
            .get(&MetricId::custom("model_measure")),
        Some(&2.0)
    );
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::Relaxed),
        1,
        "model-supplied DV01 must not trigger repricing"
    );
}

#[test]
fn instrument_model_override_controls_metric_repricing() {
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::metrics::MetricId;
    let (bond, market) = credit_bond();
    let (registry, calls) =
        super::counted_registry(PricerKey::new(InstrumentType::Bond, ModelKey::HazardRate));
    let result = bond
        .price_with_metrics(
            &market,
            time::macros::date!(2025 - 01 - 15),
            &[MetricId::Dv01],
            PricingOptions::default()
                .with_model(ModelKey::HazardRate)
                .with_registry(Arc::new(registry)),
        )
        .expect("explicit hazard model");
    // Zero recovery, 2% constant hazard. Each scheduled amount pays
    // only upon survival to its USNY payment date.
    assert!((result.value.amount() - 1043.7642633767).abs() < 1e-8);
    assert!((result.get_measures()["dv01"] - (-0.479526862551)).abs() < 1e-9);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        3,
        "base and both hazard-model repricings"
    );
}

pub(super) fn credit_bond() -> (
    finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    Market,
) {
    use finstack_quant_core::{dates::DayCount, market_data::term_structures::HazardCurve};
    let as_of = time::macros::date!(2025 - 01 - 15);
    let mut bond = fixed_test_bond();
    bond.credit_curve_id = Some("USD-CREDIT".into());
    let market = Market::new()
        .insert(flat_discount_curve("USD-TREASURY", as_of))
        .expect("discount")
        .insert(
            HazardCurve::flat("USD-CREDIT", as_of, 0.02, 0.0, DayCount::Act365F)
                .expect("zero recovery"),
        )
        .expect("hazard");
    (bond, market)
}

/// Regression guard: empty metrics slice must not cause a difference in PV.
/// Any future refactor that accidentally introduces metric-side-effects on PV
/// will be caught here.
#[test]
fn empty_metrics_does_not_alter_pv() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::instruments::Instrument;
    use time::macros::date;

    let as_of: Date = date!(2025 - 01 - 15);
    let bond = fixed_test_bond();
    let disc = flat_discount_curve("USD-TREASURY", as_of);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let registry = STANDARD.pricers();

    let baseline = bond
        .value(&market, as_of)
        .expect("bond.value should succeed");

    let with_metrics = registry
        .price_with_metrics(
            &bond,
            ModelKey::Discounting,
            &market,
            as_of,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("registry price_with_metrics should succeed");

    assert!((baseline.amount() - BOND_PV).abs() < 1e-8);
    assert!((with_metrics.value.amount() - BOND_PV).abs() < 1e-8);
    assert!(with_metrics.get_measures().is_empty());
}
