//! Pricing-engine components for fixed-income bonds.
//!
#![allow(clippy::expect_used, clippy::panic)]

use super::bond_valuator::BondValuator;
use super::tree_pricer::TreePricer;
use crate::bond::types::{Bond, CallPut, CallPutSchedule};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use time::Month;
fn create_test_bond() -> Bond {
    use crate::bond::CashflowSpec;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    Bond::builder()
        .id("TEST_BOND".into())
        .notional(Money::from((
            1000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5),
        )
        .call_put_opt(None)
        .attributes(Default::default())
        .settlement_convention_opt(Some(crate::bond::BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("weekends_only".into()),
            ..Default::default()
        }))
        .build()
        .expect("Bond builder should succeed with valid test data")
}
fn create_callable_bond() -> Bond {
    let mut bond = create_test_bond();
    let call_date = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 102.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(call_put);
    bond
}
fn create_make_whole_callable_bond() -> Bond {
    let mut bond = create_test_bond();
    let call_date = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 102.0,
        make_whole: Some(crate::bond::MakeWholeSpec {
            reference_curve_id: CurveId::from("USD-TSY"),
            spread_bp: 25.0,
        }),
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(call_put);
    bond
}
fn create_test_market_context() -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let discount_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.85), (10.0, 0.70)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("DiscountCurve builder should succeed with valid test data");
    let treasury_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-TSY")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.985), (5.0, 0.93), (10.0, 0.86)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Treasury curve should build");
    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(treasury_curve)
        .expect("insert market curve")
}
#[test]
fn test_bond_valuator_creation() {
    let mut bond = create_test_bond();
    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new(bond, &market_context, as_of, 5.0, 50);
    assert!(valuator.is_ok());
    let valuator = valuator.expect("BondValuator creation should succeed in test");
    assert!(valuator.cashflow_vec.iter().any(|&c| c > 0.0));
    assert!(market_context.get_discount("USD-OIS").is_ok());
}
/// Price `bond` on its own tree configuration at `oas_bp`, quote the result
/// as a dirty currency amount, and solve it back through the production OAS metric.
fn oas_metric_round_trip(bond: &Bond, oas_bp: f64) -> f64 {
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let quote = crate::bond::pricing::settlement::QuoteDateContext::new(bond, &market, as_of)
        .expect("quote context");
    let pricer =
        TreePricer::with_config(super::bond_tree_config(bond, &market).expect("tree config"));
    let buyer_pv = pricer
        .prepare_buyer_claim(bond, &market, as_of, quote.quote_date)
        .expect("prepare buyer claim")
        .price(oas_bp)
        .expect("buyer claim at OAS")
        .amount;
    let f_df =
        crate::bond::pricing::settlement::financing_df(bond, &market, as_of, quote.quote_date)
            .expect("financing df");
    let dirty = buyer_pv / f_df;
    let mut quoted = bond.clone();
    quoted.instrument_pricing_overrides.market_quotes = Default::default();
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_dirty_price_currency = Some(dirty);
    let result = quoted
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(finstack_quant_valuations_core::pricer::ModelKey::Tree),
        )
        .expect("OAS metric");
    result.get_measures()["oas"]
}
#[test]
fn oas_metric_round_trips_a_tree_price_for_plain_and_callable_bonds() {
    let mut plain = create_test_bond();
    plain.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    plain.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    plain.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    plain
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    for bond in [plain, create_callable_bond()] {
        let implied = oas_metric_round_trip(&bond, 150.0);
        assert!(
            (implied - 0.015).abs() < 1.0e-8,
            "{}: OAS metric must recover 150bp, got {implied}",
            bond.id.as_str()
        );
    }
}
#[test]
fn test_bond_valuator_with_calls() {
    let mut bond = create_callable_bond();
    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new(bond, &market_context, as_of, 5.0, 50)
        .expect("BondValuator creation should succeed in test");
    assert!(valuator.call_vec.iter().any(|c| c.is_some()));
    assert!(valuator.put_vec.iter().all(|p| p.is_none()));
}

#[test]
fn test_bond_valuator_maps_call_window_to_exercise_candidates() {
    // A call window is exercisable at its ends, the coupon dates inside it and
    // month-ends. Month-ends are closer together than this 0.1-year uniform
    // grid, so each of the 11 steps spanning 2027-01-01..2028-01-01 carries a
    // call.
    let bond = create_test_bond();
    let mut json = serde_json::to_value(&bond).expect("Bond serialization should succeed");
    json.as_object_mut()
        .expect("serialized bond should be an object")
        .insert(
            "call_put".to_string(),
            serde_json::json!({
                "calls": [{
                    "start": "2027-01-01",
                    "end": "2028-01-01",
                    "price_pct_of_par": 101.0
                }],
                "puts": []
            }),
        );
    let mut bond: Bond = serde_json::from_value(json).expect("bond should accept call periods");

    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new(bond, &market_context, as_of, 5.0, 50)
        .expect("BondValuator creation should succeed in test");

    let call_steps = valuator.call_vec.iter().filter(|c| c.is_some()).count();
    assert_eq!(
        call_steps, 11,
        "every step inside the window should carry a call"
    );
}

#[test]
fn test_windowed_call_lowers_pv_vs_endpoint_only_exercise() {
    // More exercise opportunities can only increase the issuer option value,
    // so the windowed callable PV must be <= the single-endpoint callable PV.
    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let pricer = TreePricer::with_config(super::TreePricerConfig {
        tree_steps: 200,
        tree_model: super::TreeModelChoice::HullWhite {
            kappa: 0.03,
            sigma: 0.01,
        },
        tree_discount_curve_id: None,
        tree_compounding: finstack_quant_core::math::Compounding::Continuous,
    });

    let mut single = create_test_bond();
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: Date::from_calendar_date(2027, Month::January, 1).expect("date"),
        end: Date::from_calendar_date(2027, Month::January, 1).expect("date"),
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    single.call_put = Some(call_put);

    let mut windowed = create_test_bond();
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: Date::from_calendar_date(2027, Month::January, 1).expect("date"),
        end: Date::from_calendar_date(2029, Month::January, 1).expect("date"),
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    windowed.call_put = Some(call_put);

    let pv_single = pricer
        .price_at_oas(&single, &market_context, as_of, 0.0)
        .expect("single-date callable PV");
    let pv_windowed = pricer
        .price_at_oas(&windowed, &market_context, as_of, 0.0)
        .expect("windowed callable PV");

    assert!(
        pv_windowed <= pv_single + 1e-9,
        "windowed callable must not be worth more than endpoint-only: windowed={pv_windowed}, single={pv_single}"
    );
}

#[test]
fn test_bond_valuator_make_whole_call_exceeds_floor_when_reference_curve_is_low() {
    let mut bond = create_make_whole_callable_bond();
    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new(bond, &market_context, as_of, 5.0, 50)
        .expect("BondValuator creation should succeed in test");

    let (call_step, call_price) = valuator
        .call_vec
        .iter()
        .enumerate()
        .find_map(|(idx, price)| price.map(|value| (idx, value)))
        .expect("call price should be present");
    // Six remaining ACT/365F coupons plus principal, log-linear Treasury
    // discount factors and 25 bp continuous make-whole spread.
    assert_eq!(valuator.outstanding_principal_vec[call_step], 1000.0);
    assert!(
        (call_price - 1096.3947364424102).abs() < 1e-9,
        "{call_price}"
    );
}

#[test]
fn test_bond_valuator_street_call_redemption_includes_accrued_interest() {
    let mut bond = create_test_bond();
    let call_date = Date::from_calendar_date(2027, Month::April, 1).expect("Valid test date");
    let mut call_put = CallPutSchedule::default();
    call_put.calls.push(CallPut {
        start: call_date,
        end: call_date,
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(call_put);

    let market_context = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new(bond, &market_context, as_of, 5.0, 50)
        .expect("BondValuator creation should succeed in test");

    let (call_step, call_price) = valuator
        .call_vec
        .iter()
        .enumerate()
        .find_map(|(idx, price)| price.map(|value| (idx, value)))
        .expect("call price should be present");
    // USD 1,012.328767 on April 1, 2027 (par and 90 days of ACT/365F
    // interest), discounted to year 2.2 using the 1Y–5Y log-linear segment.
    assert_eq!(call_step, 22);
    assert_eq!(valuator.outstanding_principal_vec[call_step], 1000.0);
    assert!(
        (call_price - 1010.8952937882319).abs() < 1e-9,
        "{call_price}"
    );
}

#[test]
fn test_rates_credit_default_lowers_price() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_models::trees::tree_framework::LatticeSpread;
    use finstack_quant_models::trees::two_factor_rates_credit::{
        RatesCreditConfig, RatesCreditTree,
    };

    let mut bond = create_test_bond();
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let discount_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (5.0, 0.85)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Curve builder should succeed with valid test data");

    let low_hazard = HazardCurve::builder("HAZ-LOW")
        .base_date(base_date)
        .recovery_rate(0.4)
        .knots([(5.0, 0.01)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("Curve builder should succeed with valid test data");
    let _high_hazard = HazardCurve::builder("HAZ-HIGH")
        .base_date(base_date)
        .recovery_rate(0.4)
        .knots([(5.0, 0.05)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("Curve builder should succeed with valid test data");

    let ctx_low = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(low_hazard)
        .expect("insert market curve");
    let discount_curve2 =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (5.0, 0.85)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Curve builder should succeed with valid test data");
    let high_hazard2 =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("HAZ-HIGH")
            .base_date(base_date)
            .recovery_rate(0.4)
            .knots([(5.0, 0.05)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("Curve builder should succeed with valid test data");
    let ctx_high = MarketContext::new()
        .insert(discount_curve2)
        .expect("insert market curve")
        .insert(high_hazard2)
        .expect("insert market curve");

    let as_of = base_date;
    let time_to_maturity = bond
        .cashflow_spec
        .day_count()
        .year_fraction(
            as_of,
            bond.maturity,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("maturity year fraction");
    let steps = 40usize;

    let maturity = bond.maturity;
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator_low = BondValuator::new(bond.clone(), &ctx_low, as_of, time_to_maturity, steps)
        .expect("valuator");
    let valuator_high =
        BondValuator::new(bond, &ctx_high, as_of, time_to_maturity, steps).expect("valuator");

    let disc_low = ctx_low
        .get_discount("USD-OIS")
        .expect("Discount curve should exist");
    let low_hc_ref = ctx_low
        .get_hazard("HAZ-LOW")
        .expect("Hazard curve should exist in test context");
    let mut tree_low = RatesCreditTree::new(RatesCreditConfig {
        steps,
        ..Default::default()
    });
    let low_targets = crate::rates_credit::build_rates_credit_targets(
        disc_low.as_ref(),
        low_hc_ref.as_ref(),
        as_of,
        maturity,
        time_to_maturity,
        steps,
    )
    .expect("low targets");
    tree_low.calibrate(&low_targets).expect("calibration low");

    let disc_high = ctx_high
        .get_discount("USD-OIS")
        .expect("Discount curve should exist");
    let high_hc_ref = ctx_high
        .get_hazard("HAZ-HIGH")
        .expect("Hazard curve should exist in test context");
    let mut tree_high = RatesCreditTree::new(RatesCreditConfig {
        steps,
        ..Default::default()
    });
    let high_targets = crate::rates_credit::build_rates_credit_targets(
        disc_high.as_ref(),
        high_hc_ref.as_ref(),
        as_of,
        maturity,
        time_to_maturity,
        steps,
    )
    .expect("high targets");
    tree_high
        .calibrate(&high_targets)
        .expect("calibration high");

    let oas_bp = 0.0;

    let pv_low = tree_low
        .price_with_node_coupons(LatticeSpread::continuous(oas_bp), &valuator_low, &[])
        .expect("price low");

    let pv_high = tree_high
        .price_with_node_coupons(LatticeSpread::continuous(oas_bp), &valuator_high, &[])
        .expect("price high");

    assert!(pv_high < pv_low, "pv_high={} pv_low={}", pv_high, pv_low);
}
#[test]
fn test_accrued_interest_via_quote_context() {
    use crate::bond::pricing::settlement::QuoteDateContext;

    let bond = create_test_bond();
    let market_context = create_test_market_context();

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let ctx_issue = QuoteDateContext::new(&bond, &market_context, issue)
        .expect("QuoteDateContext should succeed in test");
    assert!(
        ctx_issue
            .accrued_at_quote_date()
            .expect("supported coupon quotation")
            >= 0.0,
        "Accrued at issue quote_date should be non-negative"
    );

    let mid_period = Date::from_calendar_date(2025, Month::April, 1).expect("Valid test date");
    let ctx_mid = QuoteDateContext::new(&bond, &market_context, mid_period)
        .expect("QuoteDateContext should succeed in test");
    assert!(
        ctx_mid
            .accrued_at_quote_date()
            .expect("supported coupon quotation")
            > 0.0,
        "Accrued mid-period should be positive"
    );
}
#[test]
fn bdt_tree_accepts_more_than_one_thousand_steps() {
    // The BDT step-alignment search used `clamp(tree_steps, 1000)`, which
    // panics (min > max) once tree_steps exceeds 1000.
    let mut bond = create_test_bond();
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: Date::from_calendar_date(2027, Month::January, 1).expect("date"),
            end: Date::from_calendar_date(2027, Month::January, 1).expect("date"),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default();
    bond.instrument_pricing_overrides.model_config.bdt_sigma = Some(0.20);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::BlackDermanToy);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(1200);
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let config = super::bond_tree_config(&bond, &create_test_market_context()).expect("config");
    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let price = TreePricer::with_config(config)
        .price_at_oas(&bond, &market, as_of, 0.0)
        .expect("1,200-step BDT price");
    assert!(price.is_finite() && price > 0.0);
}

/// Callable bond with every pricing override cleared, so the tests below
/// control exactly which model inputs the tree sees.
fn bare_callable_bond() -> Bond {
    let mut bond = create_callable_bond();
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default();
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond
}

// The 2027 par-plus-two call is European. Jamshidian decomposition
// with 5% mean reversion and 1% volatility gives USD 1,042.15745.
// Allow half a basis point of face for 100-step lattice discretization.
fn assert_hw_callable(bond: &Bond, market: &MarketContext, pv: f64) {
    let config = super::bond_tree_config(bond, market).expect("tree settings");
    assert!(matches!(
        config.tree_model,
        super::TreeModelChoice::HullWhite {
            kappa: 0.05,
            sigma: 0.01
        }
    ));
    assert_eq!(config.tree_steps, 100);
    assert!((pv - 1042.1574520254674).abs() < 0.05, "{pv}");
}

fn bond_tree_price(bond: &Bond) -> finstack_quant_core::Result<f64> {
    let market = create_test_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    bond.price_for_model_raw(
        finstack_quant_valuations_core::pricer::ModelKey::Tree,
        &market,
        as_of,
    )
}

#[test]
fn bond_tree_ignores_implied_volatility() {
    let mut hw_only = bare_callable_bond();
    hw_only
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    hw_only.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    let mut with_option_vol = hw_only.clone();
    with_option_vol
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);

    let market = create_test_market_context();
    let hw_price = bond_tree_price(&hw_only).expect("Hull-White price");
    let quoted_price = bond_tree_price(&with_option_vol).expect("quoted price");
    assert_hw_callable(&hw_only, &market, hw_price);
    assert_hw_callable(&with_option_vol, &market, quoted_price);
    assert_eq!(hw_price, quoted_price);
}

#[test]
fn bond_tree_requires_short_rate_sigma() {
    let option_vol_only = {
        let mut bond = bare_callable_bond();
        bond.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.01);
        bond
    };
    let sigma_only = {
        let mut bond = bare_callable_bond();
        bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
        bond
    };
    for (label, bond, expected) in [
        (
            "no volatility",
            bare_callable_bond(),
            "instrument_pricing_overrides.model_config.hw1f_sigma",
        ),
        (
            "option vol only",
            option_vol_only,
            "instrument_pricing_overrides.model_config.hw1f_sigma",
        ),
        (
            "sigma without mean reversion",
            sigma_only,
            "instrument_pricing_overrides.model_config.hw1f_mean_reversion",
        ),
    ] {
        let error = bond_tree_price(&bond).expect_err(label);
        assert!(error.to_string().contains(expected), "{label}: {error}");
    }
}

#[test]
fn bond_tree_reads_hw1f_parameters_from_scoped_market_block() {
    use finstack_quant_core::market_data::context::SwaptionHullWhiteModel;

    let mut bond = bare_callable_bond();
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let market = create_test_market_context()
        .insert_swaption_hw1f(SwaptionHullWhiteModel {
            curve_id: "USD-OIS".into(),
            base_date: as_of,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            kappa: 0.05,
            sigma: 0.01,
        })
        .expect("scoped hw1f");
    let pv = bond
        .price_for_model_raw(
            finstack_quant_valuations_core::pricer::ModelKey::Tree,
            &market,
            as_of,
        )
        .expect("tree price from scoped market block");
    assert_hw_callable(&bond, &market, pv);
}

#[test]
fn bond_bdt_tree_reads_bdt_sigma() {
    let mut bond = bare_callable_bond();
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    bond.instrument_pricing_overrides.model_config = serde_json::from_value(serde_json::json!({
        "tree_model": "black_derman_toy",
        "bdt_sigma": 0.20,
        "tree_steps": 100
    }))
    .expect("bdt_sigma is a model_config field");
    let pv = bond_tree_price(&bond).expect("BDT tree price");
    let market = create_test_market_context();
    let config = super::bond_tree_config(&bond, &market).expect("tree settings");
    assert!(matches!(
        config.tree_model,
        super::TreeModelChoice::BlackDermanToy { sigma: 0.20 }
    ));
    // Offline 100-step binomial rollback with simple money-market
    // discounting and the Euler-Maclaurin exercise-boundary correction.
    assert!((pv - 1043.673416146713).abs() < 1e-6, "{pv}");

    // The option-vol quote is not a BDT input.
    let mut option_vol_only = bare_callable_bond();
    option_vol_only
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::BlackDermanToy);
    option_vol_only
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let error = bond_tree_price(&option_vol_only).expect_err("BDT needs bdt_sigma");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.model_config.bdt_sigma")
    );
}

/// Risk-free (no `credit_curve_id`) callable floating-rate note on the
/// rates-only tree, with a par call on a coupon date.
fn risk_free_callable_frn(maturity: Date) -> Bond {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");
    let call_date = Date::from_calendar_date(2027, Month::January, 15).expect("Valid test date");
    let mut bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "RISK_FREE_CALLABLE_FRN".into(),
            notional: Money::from((1000_i64, finstack_quant_core::currency::Currency::USD)),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 200.into(),
            issue_date: issue,
            maturity,
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .expect("floating bond builds");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond
}

fn frn_market() -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let forward = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-SOFR-3M",
        base_date,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");
    create_test_market_context()
        .insert(forward)
        .expect("insert market curve")
}

#[test]
fn risk_free_floating_callable_prices_on_deterministic_hull_white_tree() {
    let market = frn_market();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("Valid test date");
    let price = |bond: &Bond, model: finstack_quant_valuations_core::pricer::ModelKey| {
        bond.price_for_model_raw(model, &market, as_of)
    };

    // Every remedy the rates-only tree's errors name must be one it accepts.
    let bare = risk_free_callable_frn(maturity);
    let error = price(
        &bare,
        finstack_quant_valuations_core::pricer::ModelKey::Tree,
    )
    .expect_err("no HW1F inputs");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.model_config.hw1f_sigma"),
        "{error}"
    );
    let mut stochastic = bare.clone();
    stochastic
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    stochastic
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    let error = price(
        &stochastic,
        finstack_quant_valuations_core::pricer::ModelKey::Tree,
    )
    .expect_err("stochastic rates-only tree preprojects floating coupons");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.model_config.hw1f_sigma = 0"),
        "{error}"
    );

    let mut deterministic = stochastic;
    deterministic
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.0);
    let pv = price(
        &deterministic,
        finstack_quant_valuations_core::pricer::ModelKey::Tree,
    )
    .expect("hw1f_sigma = 0 prices a floating callable on the rates-only tree");

    // USD 1,000, eight quarterly SOFR + 200 bp coupons until the par
    // exercise on 2027-01-15. Offline QuantLib 1.43 US payment dates and
    // ACT/360 forwards from the 4% continuous ACT/365F curve, discounted
    // on the log-linear OIS curve. USD 1e-6 allows tree roundoff.
    assert!(
        (pv - 1_045.9202014610546).abs() < 1e-6,
        "deterministic HW tree {pv}"
    );

    // Zero volatility still requires the mean reversion.
    let mut sigma_zero_only = bare;
    sigma_zero_only
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.0);
    let error = price(
        &sigma_zero_only,
        finstack_quant_valuations_core::pricer::ModelKey::Tree,
    )
    .expect_err("hw1f_sigma = 0 without mean reversion");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.model_config.hw1f_mean_reversion"),
        "{error}"
    );
}

#[test]
fn bond_tree_model_selector_rejects_retired_vol_model_key() {
    let hull_white: finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig =
        serde_json::from_value(serde_json::json!({ "tree_model": "hull_white" }))
            .expect("tree_model is a model_config field");
    assert_eq!(
        hull_white.tree_model,
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite)
    );
    // schema-rejection-test: `vol_model` is now `tree_model`
    let retired = serde_json::json!({ "vol_model": "black", "bdt_sigma": 0.20 });
    assert!(
        serde_json::from_value::<
            finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig,
        >(retired)
        .is_err()
    );
}
