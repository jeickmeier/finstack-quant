//! Structured-credit checks on the two recorded deals beyond their pinned values.

use super::load;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::pricer::parse_boxed_instrument_from_json;

const ABS: &str = "structured_credit/abs_credit_card_senior";
const CLO: &str = "structured_credit/clo_mezzanine_base_case";

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() < tolerance,
        "expected {expected:.15}, got {actual:.15}"
    );
}

fn assert_close_relative(actual: f64, expected: f64, relative_tolerance: f64) {
    let tolerance = expected.abs().max(1.0) * relative_tolerance;
    assert!(
        (actual - expected).abs() < tolerance,
        "expected {expected:.15}, got {actual:.15} (tolerance {tolerance:.3e})"
    );
}

#[test]
fn structured_credit_dependencies_preserve_curve_roles_and_fixing_ids() {
    let pin = load(ABS);
    let envelope: InstrumentEnvelope = serde_json::from_value(pin.instrument)
        .expect("parse structured-credit instrument envelope");
    let instrument = envelope.instrument;
    let InstrumentJson::StructuredCredit(instrument) = instrument else {
        panic!("fixture should contain structured credit");
    };

    let dependencies = instrument
        .market_dependencies()
        .expect("collect structured-credit dependencies");
    let discount_curves: Vec<_> = dependencies
        .curves
        .discount_curves
        .iter()
        .map(|id| id.as_str())
        .collect();
    let forward_curves: Vec<_> = dependencies
        .curves
        .forward_curves
        .iter()
        .map(|id| id.as_str())
        .collect();

    assert_eq!(discount_curves, ["USD-SOFR-DISC"]);
    assert_eq!(forward_curves, ["SOFR-3M"]);
    assert!(dependencies.curves.credit_curves.is_empty());
    assert!(dependencies.curves.inflation_curves.is_empty());
    assert_eq!(dependencies.series_ids, ["FIXING:SOFR-3M"]);
    assert!(dependencies.market_scalar_ids.is_empty());
    assert!(dependencies.volatility_dependencies.is_empty());
    assert!(dependencies.fx_pairs.is_empty());
}

#[test]
fn structured_credit_default_claim_inputs_reconcile() {
    use time::macros::date;

    for name in [ABS, CLO] {
        let pin = load(name);
        let instrument_json = serde_json::to_string(&pin.instrument).unwrap();
        let instrument = parse_boxed_instrument_from_json(&instrument_json, None, None)
            .expect("default claim and tranche state must be valid");
        let deal = instrument
            .as_instrument()
            .as_any()
            .downcast_ref::<finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit>()
            .unwrap();
        let asset = deal
            .pool
            .assets
            .iter()
            .find(|asset| asset.id.as_str() == "BOND1")
            .unwrap();
        assert!(asset.defaulted);
        assert_eq!(asset.default_date, Some(date!(2026 - 04 - 01)));
        assert_eq!(asset.balance.amount(), 8_000_000.0);
        let claim = asset.recovery_amount.unwrap();
        assert_eq!(claim.currency(), asset.balance.currency());
        assert_eq!(claim.amount(), 1_000_000.0);
        assert_eq!(
            deal.pool.performing_balance().unwrap().amount(),
            12_000_000.0
        );
        assert_eq!(deal.pool.cumulative_defaults, asset.balance);
        assert_eq!(deal.pool.cumulative_recoveries.amount(), 0.0);
        assert_eq!(deal.credit_model.recovery_spec.get_lag_months(), 9);
        // USD 7M of historical loss is already reflected, USD 5M
        // in equity and USD 2M in the senior note.
        assert_eq!(deal.tranches.tranches.len(), 2);
        for tranche in &deal.tranches.tranches {
            match tranche.id.as_str() {
                "EQUITY" => {
                    assert_eq!(tranche.original_balance.amount(), 5_000_000.0);
                    assert_eq!(tranche.current_balance.amount(), 0.0);
                }
                "SENIOR" => {
                    assert_eq!(tranche.original_balance.amount(), 45_000_000.0);
                    assert_eq!(tranche.current_balance.amount(), 43_000_000.0);
                }
                id => panic!("unexpected tranche {id}"),
            }
        }
    }
}

#[test]
fn structured_credit_default_claim_is_paid_once_without_repeating_historical_loss() {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::{currency::Currency, money::Money};
    use time::macros::date;

    let pin = load(ABS);
    let envelope: InstrumentEnvelope = serde_json::from_value(pin.instrument).unwrap();
    let InstrumentJson::StructuredCredit(mut deal) = envelope.instrument else {
        panic!("expected structured credit");
    };
    deal.pool.assets.retain(|asset| asset.defaulted);
    // The empty market cannot project the fixture swap; this test is
    // about the default claim, not the hedge.
    deal.hedge_swaps.clear();
    let zero = Money::from((0_i64, Currency::USD));
    deal.pool.collection_account = zero;
    deal.pool.reserve_account = zero;
    deal.pool.excess_spread_account = zero;
    for tranche in &mut deal.tranches.tranches {
        tranche.coupon = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        };
    }
    let flows = (deal)
        .tranche_cashflows("SENIOR", &MarketContext::new(), date!(2026 - 04 - 30))
        .expect("the only future collateral receipt is the outstanding default claim");
    let principal: Vec<_> = flows
        .principal_flows
        .iter()
        .filter(|(_, amount)| amount.amount() > 0.0)
        .copied()
        .collect();
    assert_eq!(
        principal,
        vec![(
            date!(2027 - 01 - 04),
            Money::from((1_000_000_i64, Currency::USD))
        )]
    );
    assert_eq!(flows.total_principal.amount(), 1_000_000.0);
    assert_eq!(flows.total_interest.amount(), 0.0);
    // The claim is the deal's only remaining collateral, so the 42M the
    // senior never receives is realized once, as a principal shortfall on
    // the final settlement date — not as a repeat of the historical loss.
    assert_eq!(
        flows.writedown_flows,
        vec![(
            date!(2027 - 01 - 04),
            Money::from((42_000_000_i64, Currency::USD))
        )]
    );
    assert_eq!(flows.total_writedown.amount(), 42_000_000.0);
    assert_eq!(flows.final_balance.amount(), 0.0);
}

#[test]
fn structured_credit_spread_quote_reprices_to_recorded_values() {
    // Each pin's NPV, forward CS01, and continuous ACT/365F
    // z-spread are independent references. The dirty prices are market
    // quotes, not prices synthesized from the same waterfall pricer.
    for name in [ABS, CLO] {
        let pin = load(name);
        let market = pin.market();
        let envelope: InstrumentEnvelope = serde_json::from_value(pin.instrument.clone()).unwrap();
        let InstrumentJson::StructuredCredit(_) = envelope.instrument else {
            panic!("expected structured credit");
        };
        assert_eq!(pin.metric_models["cs01"], "discounting");
        assert_eq!(pin.metric_models["z_spread"], "discounting");
        let result = pin.price(
            &market,
            "discounting",
            &["cs01".to_string(), "z_spread".to_string()],
        );
        assert_close_relative(result.value.amount(), pin.expected["npv"], 2e-10);
        assert_close(
            result.get_measures()["z_spread"],
            pin.expected["z_spread"],
            1e-10,
        );
        assert_close_relative(result.get_measures()["cs01"], pin.expected["cs01"], 2e-10);
    }
}

#[test]
fn structured_credit_dv01_matches_declared_curve_repricing() {
    use finstack_quant_valuations::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    let pin = load(ABS);
    let market = pin.market();
    let instrument_json = serde_json::to_string(&pin.instrument).expect("serialize instrument");

    let registry_result = pin.price(&market, &pin.model, &["dv01".to_string()]);
    // December 2026 curve-role repricing references, USD per 1 bp.
    // Joint shocks include a cross-term from the waterfall triggers.
    let as_of = finstack_quant_core::dates::parse_iso_date(&pin.metadata.valuation_date).unwrap();
    let instrument = parse_boxed_instrument_from_json(&instrument_json, None, None).unwrap();
    let mut context = MetricContext::new(
        Arc::from(instrument.as_instrument().clone_box()),
        Arc::new(market),
        as_of,
        registry_result.value,
        MetricContext::default_config(),
    );
    let parallel = |config| UnifiedDv01Calculator::new(config);
    let discount = parallel(Dv01CalculatorConfig::parallel_discount_only())
        .calculate(&mut context)
        .unwrap();
    let projection = parallel(Dv01CalculatorConfig::parallel_forward_only())
        .calculate(&mut context)
        .unwrap();
    let combined = parallel(Dv01CalculatorConfig::parallel_combined())
        .calculate(&mut context)
        .unwrap();
    // Wave 7F account-exhaustion check sweeps $75k excess_spread_account at legal
    // final 2034-01-01 instead of 2030-10-01, shifting discount DV01 from
    // -3_087.066 to -3_100.210 (Decision #28A).
    assert_close(discount, -3_100.209_967_149_422, 1e-6);
    assert_close(projection, 2_825.457_191_979_512_6, 1e-6);
    assert_close(combined, pin.expected["dv01"], 1e-6);
    assert_close(registry_result.get_measures()["dv01"], combined, 1e-8);
}
