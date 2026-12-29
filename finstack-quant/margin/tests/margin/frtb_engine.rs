//! FRTB scenario selection, charge calculation and reconciliation.

use finstack_quant_core::currency::Currency;
use finstack_quant_margin::regulatory::frtb::{
    CorrelationScenario, DrcPosition, DrcSector, DrcSeniority, FrtbRiskClass, FrtbSbaEngine,
    FrtbSbaResult, FrtbSensitivities, GIRR_DELTA_TENORS, RraoPosition,
};

// Constructor tests

#[test]
fn default_creates_engine() {
    let engine = FrtbSbaEngine::default();
    assert_eq!(engine.scenarios().len(), 3);
    assert_eq!(engine.risk_classes().len(), FrtbRiskClass::ALL.len());
}

#[test]
fn new_rejects_empty_scenarios() {
    let err = FrtbSbaEngine::new(vec![], FrtbRiskClass::ALL.to_vec()).expect_err("empty scenarios");
    assert!(err.to_string().contains("scenario"));
}

#[test]
fn new_rejects_empty_risk_classes() {
    let err = FrtbSbaEngine::new(CorrelationScenario::ALL.to_vec(), vec![])
        .expect_err("empty risk classes");
    assert!(err.to_string().contains("risk class"));
}

// FRTB delta: single GIRR factor

#[test]
fn single_girr_delta_produces_positive_charge() {
    let engine = FrtbSbaEngine::new(CorrelationScenario::ALL.to_vec(), vec![FrtbRiskClass::Girr])
        .expect("build");

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 100_000.0)
        .expect("valid GIRR delta");

    let result = engine.calculate(&sens).expect("calculate");
    // RW for 5Y = 1.1, so WS = 100K * 1.1 = 110K.
    // Single factor in single bucket: charge = |WS| = 110K.
    assert!((result.total - 110_000.0).abs() < 1e-8);
    assert!((result.delta_by_risk_class[&FrtbRiskClass::Girr] - 110_000.0).abs() < 1e-8);
}

#[test]
fn same_tenor_distinct_yield_curves_retain_basis_risk() {
    let engine = FrtbSbaEngine::new(vec![CorrelationScenario::Medium], vec![FrtbRiskClass::Girr])
        .expect("build");
    let mut sensitivities = FrtbSensitivities::new(Currency::USD);
    let amount = 90.909_090_909_090_9;
    sensitivities
        .add_girr_delta(Currency::USD, "USD-OIS", "5Y", amount)
        .expect("admit OIS risk");
    sensitivities
        .add_girr_delta(Currency::USD, "USD-SOFR-3M", "5Y", -amount)
        .expect("admit term risk");
    let result = engine.calculate(&sensitivities).expect("calculate");
    assert!((result.total - 4.47213595499958).abs() < 1e-10);

    let rows = sensitivities.to_rows().expect("table rows");
    assert_eq!(
        FrtbSensitivities::from_rows(Currency::USD, &rows).expect("restore table"),
        sensitivities,
    );
    let mut document = serde_json::to_value(&sensitivities).expect("serialize");
    assert_eq!(
        serde_json::from_value::<FrtbSensitivities>(document.clone()).expect("restore JSON"),
        sensitivities,
    );
    let entries = document["girr_delta"].as_array_mut().expect("yield rows");
    entries.push(entries[0].clone());
    let error = serde_json::from_value::<FrtbSensitivities>(document).expect_err("duplicate");
    assert!(error.to_string().contains("duplicate FRTB girr_delta"));
    assert!(
        sensitivities
            .add_girr_delta(Currency::USD, "", "5Y", amount)
            .is_err()
    );
    assert!(
        sensitivities
            .add_girr_delta(Currency::USD, "USD-OIS", "7Y", amount)
            .is_err()
    );
    assert_eq!(sensitivities.girr_delta.len(), 2);
}

#[test]
fn calculate_rejects_unknown_labels_buckets_and_non_finite_values() {
    let engine = FrtbSbaEngine::default();

    let mut unknown_tenor = FrtbSensitivities::new(Currency::USD);
    unknown_tenor
        .girr_delta
        .insert((Currency::USD, "USD-OIS".into(), "0.25y".into()), 100.0);
    assert!(engine.calculate(&unknown_tenor).is_err());

    let mut unknown_bucket = FrtbSensitivities::new(Currency::USD);
    assert!(unknown_bucket.add_equity_delta("ACME", 99, 100.0).is_err());
    assert!(unknown_bucket.equity_delta.is_empty());
    unknown_bucket
        .equity_delta
        .insert(("ACME".into(), 99), 100.0);
    assert!(engine.calculate(&unknown_bucket).is_err());

    let mut non_finite = FrtbSensitivities::new(Currency::USD);
    non_finite
        .girr_delta
        .insert((Currency::USD, "USD-OIS".into(), "5Y".into()), f64::NAN);
    assert!(engine.calculate(&non_finite).is_err());
}

// FRTB equity delta

#[test]
fn equity_delta_charge_reflects_risk_weight() {
    let engine = FrtbSbaEngine::new(
        vec![CorrelationScenario::Medium],
        vec![FrtbRiskClass::Equity],
    )
    .expect("build");

    let mut sens = FrtbSensitivities::new(Currency::USD);
    // Bucket 12 (indices) has RW = 15.0.
    sens.add_equity_delta("SPX", 12, 100_000.0)
        .expect("valid equity delta");

    let result = engine.calculate(&sens).expect("calculate");
    // WS = 100K * 15.0 = 1.5M.
    let expected = 1_500_000.0;
    let charge = result
        .delta_by_risk_class
        .get(&FrtbRiskClass::Equity)
        .copied()
        .expect("required FRTB entry");
    assert!(
        (charge - expected).abs() < 1e-8,
        "single equity delta: expected {expected}, got {charge}"
    );
}

// FX delta

#[test]
fn fx_delta_uniform_weight() {
    let engine = FrtbSbaEngine::new(vec![CorrelationScenario::Medium], vec![FrtbRiskClass::Fx])
        .expect("build");

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_fx_delta(Currency::EUR, Currency::USD, 100_000.0)
        .expect("valid FX delta");

    let result = engine.calculate(&sens).expect("calculate");
    // RW = 15.0, single factor: charge = 100K * 15 = 1.5M.
    let expected = 1_500_000.0;
    let charge = result
        .delta_by_risk_class
        .get(&FrtbRiskClass::Fx)
        .copied()
        .expect("required FRTB entry");
    assert!(
        (charge - expected).abs() < 1e-8,
        "FX delta: expected {expected}, got {charge}"
    );
}

// Correlation scenario monotonicity

#[test]
fn scenario_charges_differ_for_multi_factor() {
    let engine = FrtbSbaEngine::default();

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 100_000.0)
        .expect("valid GIRR delta");
    sens.add_girr_delta(Currency::EUR, "EUR-ESTR", "10Y", 80_000.0)
        .expect("valid GIRR delta");

    let result = engine.calculate(&sens).expect("calculate");
    // With multiple factors, different scenarios should produce different charges.
    let low = result
        .scenario_charges
        .get(&CorrelationScenario::Low)
        .copied()
        .expect("required FRTB entry");
    let medium = result
        .scenario_charges
        .get(&CorrelationScenario::Medium)
        .copied()
        .expect("required FRTB entry");
    let high = result
        .scenario_charges
        .get(&CorrelationScenario::High)
        .copied()
        .expect("required FRTB entry");

    // MAR21.50, USD and EUR weighted sensitivities 110k and 88k, gamma 37.5%, 50%, 62.5%.
    assert!((low - 164632.9250180534).abs() < 1e-8);
    assert!((medium - 171825.4928699464).abs() < 1e-8);
    assert!((high - 178728.84490199113).abs() < 1e-8);
    assert_eq!(result.binding_scenario, CorrelationScenario::High);
}

// DRC

#[test]
fn drc_long_position_applies_risk_weight() {
    let engine = FrtbSbaEngine::default();

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.drc_positions.push(DrcPosition {
        maturity_years: 1.0,
        issuer: "ACME".to_string(),
        jtd_amount: 1_000_000.0,
        rating_bucket: 4, // BBB -> RW = 0.06 per MAR22.24
        sector: DrcSector::Corporate,
        seniority: DrcSeniority::SeniorUnsecured,
        pnl_adjustment: 0.0,
    });

    let result = engine.calculate(&sens).expect("calculate");
    // DRC = LGD * JTD * RW = 0.75 * 1M * 0.06 = 45,000.
    let expected = 45_000.0;
    assert!(
        (result.drc - expected).abs() < 1e-8,
        "DRC: expected {expected}, got {}",
        result.drc
    );
}

/// Two issuers in *different* sector buckets should not hedge each
/// other. Previously HBR was computed globally, so a sovereign short
/// could offset a corporate long even though MAR22.23 forbids it.
#[test]
fn drc_hedge_benefit_is_per_bucket() {
    let engine = FrtbSbaEngine::default();

    let mut sens = FrtbSensitivities::new(Currency::USD);
    // Long corporate bond (FinancialsCorporate bucket).
    sens.drc_positions.push(DrcPosition {
        maturity_years: 1.0,
        issuer: "CORP_A".to_string(),
        jtd_amount: 1_000_000.0,
        rating_bucket: 4, // BBB, RW = 0.06
        sector: DrcSector::Corporate,
        seniority: DrcSeniority::SeniorUnsecured,
        pnl_adjustment: 0.0,
    });
    // Short sovereign exposure (Sovereign bucket) — must NOT hedge
    // the corporate long.
    sens.drc_positions.push(DrcPosition {
        maturity_years: 1.0,
        issuer: "SOV_A".to_string(),
        jtd_amount: -1_000_000.0,
        rating_bucket: 2, // AA, RW = 0.02
        sector: DrcSector::Sovereign,
        seniority: DrcSeniority::SeniorUnsecured,
        pnl_adjustment: 0.0,
    });

    let result = engine.calculate(&sens).expect("calculate");
    // With per-bucket HBR: corporate bucket has only a long
    // (HBR_corp = 1, DRC_corp = 0.75 * 1M * 0.06 = 45k). Sovereign
    // bucket has only a short (HBR_sov = 0, DRC_sov = 0). Total = 45k.
    // Under the buggy global HBR, the short would offset the long
    // and total would be strictly less than 45k.
    let expected = 45_000.0;
    assert!(
        (result.drc - expected).abs() < 1e-8,
        "per-bucket DRC: expected {expected}, got {} (buggy global-HBR \
         would give a smaller number because the sov short would offset \
         the corp long)",
        result.drc
    );
}

// RRAO

#[test]
fn rrao_exotic_applies_one_percent() {
    let engine = FrtbSbaEngine::default();

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.rrao_exotic_notionals.push(RraoPosition {
        instrument_id: "EXOTIC_1".to_string(),
        notional: 10_000_000.0,
        is_exotic: true,
    });

    let result = engine.calculate(&sens).expect("calculate");
    let expected = 100_000.0;
    assert!(
        (result.rrao - expected).abs() < 1e-8,
        "RRAO: expected {expected}, got {}",
        result.rrao
    );
}

#[test]
fn rrao_other_applies_point_one_percent() {
    let engine = FrtbSbaEngine::default();

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.rrao_exotic_notionals.push(RraoPosition {
        instrument_id: "GAP_1".to_string(),
        notional: 10_000_000.0,
        is_exotic: false,
    });

    let result = engine.calculate(&sens).expect("calculate");
    let expected = 10_000.0;
    assert!(
        (result.rrao - expected).abs() < 1e-8,
        "RRAO: expected {expected}, got {}",
        result.rrao
    );
}

// CSR delta: name x tenor correlation factorisation

/// Two CSR-non-sec sensitivities in the same bucket but at different
/// tenors should aggregate with effective rho = rho_name * rho_tenor.
/// Previously the code applied only rho_name (0.35), over-stating
/// capital because it ignored the additional tenor offset (0.65).
#[test]
fn csr_intra_bucket_tenor_rho_is_applied() {
    let engine = FrtbSbaEngine::new(
        vec![CorrelationScenario::Medium],
        vec![FrtbRiskClass::CsrNonSec],
    )
    .expect("build");

    // Two issuer positions, same bucket (4 = basic materials), same name,
    // different tenors: name-identity rho = 1.0, but tenor rho = 0.65
    // kicks in.
    let mut sens_diff_tenor = FrtbSensitivities::new(Currency::USD);
    sens_diff_tenor
        .add_csr_nonsec_delta("ISSUER_A", 4, "1Y", "bond", 1_000_000.0)
        .expect("valid CSR delta");
    sens_diff_tenor
        .add_csr_nonsec_delta("ISSUER_A", 4, "5Y", "bond", 1_000_000.0)
        .expect("valid CSR delta");

    // Same name, same tenor: both factors = 1, full correlation.
    let mut sens_same_tenor = FrtbSensitivities::new(Currency::USD);
    sens_same_tenor
        .add_csr_nonsec_delta("ISSUER_A", 4, "1Y", "bond", 1_000_000.0)
        .expect("valid CSR delta");
    sens_same_tenor
        .add_csr_nonsec_delta("ISSUER_A", 4, "1Y", "bond", 1_000_000.0)
        .expect("valid CSR delta");

    let charge_diff = engine
        .calculate(&sens_diff_tenor)
        .expect("calc diff")
        .delta_by_risk_class
        .get(&FrtbRiskClass::CsrNonSec)
        .copied()
        .expect("required FRTB entry");
    let charge_same = engine
        .calculate(&sens_same_tenor)
        .expect("calc same")
        .delta_by_risk_class
        .get(&FrtbRiskClass::CsrNonSec)
        .copied()
        .expect("required FRTB entry");
    // MAR21.53 bucket 4, 3% weight and 65% cross-tenor correlation.
    assert!((charge_diff - 5449770.637375485).abs() < 1e-8);
    assert_eq!(charge_same, 6_000_000.0);
    // Different-tenor charge must be strictly less than same-tenor
    // charge (otherwise the tenor correlation factor is being dropped).
    assert!(
        charge_diff < charge_same,
        "diff-tenor CSR charge ({charge_diff}) must be < same-tenor ({charge_same}) \
         because tenor rho < 1"
    );
}

// Empty sensitivities

#[test]
fn empty_sensitivities_zero_charge() {
    let engine = FrtbSbaEngine::default();
    let sens = FrtbSensitivities::new(Currency::USD);
    let result = engine.calculate(&sens).expect("calculate");
    assert!(
        result.total.abs() < 1e-10,
        "empty sensitivities: total = {}",
        result.total
    );
}

/// A component the book does not supply is a positive zero. `f64` sums
/// start from `-0.0`, which a report prints as `-0.00`; the sign is checked
/// because `-0.0 == 0.0`.
#[test]
fn absent_components_are_positive_zero() {
    let engine = FrtbSbaEngine::default();
    let empty = engine
        .calculate(&FrtbSensitivities::new(Currency::USD))
        .expect("calculate");
    let mut delta_only = FrtbSensitivities::new(Currency::USD);
    delta_only
        .add_girr_delta(Currency::USD, "USD-OIS", "5Y", 100_000.0)
        .expect("valid GIRR delta");
    let delta_only = engine.calculate(&delta_only).expect("calculate");
    for (label, value) in [
        ("empty total", empty.total),
        ("empty drc", empty.drc),
        ("empty rrao", empty.rrao),
        ("delta-only drc", delta_only.drc),
        ("delta-only rrao", delta_only.rrao),
    ] {
        assert_eq!(value, 0.0, "{label}");
        assert!(value.is_sign_positive(), "{label} is {value:?}");
    }
}

// Multi-risk-class portfolio

#[test]
fn multi_risk_class_total_exceeds_individual() {
    let engine = FrtbSbaEngine::new(
        vec![CorrelationScenario::Medium],
        FrtbRiskClass::ALL.to_vec(),
    )
    .expect("build");

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 100_000.0)
        .expect("valid GIRR delta");
    sens.add_equity_delta("AAPL", 1, 200_000.0)
        .expect("valid equity delta");
    sens.add_fx_delta(Currency::EUR, Currency::USD, 50_000.0)
        .expect("valid FX delta");

    let result = engine.calculate(&sens).expect("calculate");

    let girr_charge = result
        .delta_by_risk_class
        .get(&FrtbRiskClass::Girr)
        .copied()
        .expect("required FRTB entry");
    let equity_charge = result
        .delta_by_risk_class
        .get(&FrtbRiskClass::Equity)
        .copied()
        .expect("required FRTB entry");
    let fx_charge = result
        .delta_by_risk_class
        .get(&FrtbRiskClass::Fx)
        .copied()
        .expect("required FRTB entry");

    // Total should be the sum (FRTB SBA has no cross-risk-class diversification).
    assert!((girr_charge - 110_000.0).abs() < 1e-8);
    assert_eq!(equity_charge, 11_000_000.0);
    assert_eq!(fx_charge, 750_000.0);
    let expected_total = 11_860_000.0;
    assert!(
        (result.total - expected_total).abs() < 1e-8,
        "multi-rc total: expected {expected_total}, got {}",
        result.total
    );
}

// Correlation scenario scaling

#[test]
fn correlation_scenario_scaling() {
    let low = CorrelationScenario::Low.scale_correlation(0.5);
    let medium = CorrelationScenario::Medium.scale_correlation(0.5);
    let high = CorrelationScenario::High.scale_correlation(0.5);

    assert!(
        (low - 0.375).abs() < 1e-10,
        "Low(0.5) = max(2*0.5-1, 0.75*0.5) = 0.375"
    );
    assert!((medium - 0.5).abs() < 1e-10, "Medium(0.5) = 0.5");
    assert!((high - 0.625).abs() < 1e-10, "High(0.5) = 1.25*0.5 = 0.625");
}

#[test]
fn correlation_scenario_clamping() {
    // Low scenario: max(2*0.1 - 1, 0.75*0.1) = max(-0.8, 0.075) = 0.075.
    let low = CorrelationScenario::Low.scale_correlation(0.1);
    assert!((low - 0.075).abs() < 1e-10);

    // High scenario: min(1.25 * 0.9, 1.0) = min(1.125, 1.0) = 1.0.
    let high = CorrelationScenario::High.scale_correlation(0.9);
    assert!((high - 1.0).abs() < 1e-10);
}

// Vega charge

#[test]
fn girr_vega_single_factor() {
    let engine = FrtbSbaEngine::new(vec![CorrelationScenario::Medium], vec![FrtbRiskClass::Girr])
        .expect("build");

    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_vega(Currency::USD, "1Y", "5Y", 500_000.0)
        .expect("valid GIRR vega");

    let result = engine.calculate(&sens).expect("calculate");
    // Vega RW = 1.00 after liquidity-horizon scaling. Single factor: charge = 500K.
    let expected = 500_000.0;
    let vega_charge = result
        .vega_by_risk_class
        .get(&FrtbRiskClass::Girr)
        .copied()
        .expect("required FRTB entry");
    assert!(
        (vega_charge - expected).abs() < 1e-8,
        "GIRR vega: expected {expected}, got {vega_charge}"
    );
}

// Curvature charge

#[test]
fn girr_curvature_positive_shock() {
    let engine = FrtbSbaEngine::new(vec![CorrelationScenario::Medium], vec![FrtbRiskClass::Girr])
        .expect("build");

    let mut sens = FrtbSensitivities::new(Currency::USD);
    // CVR_up = 50K, CVR_down = 30K. max(50K, 30K) = 50K. max(50K, 0) = 50K.
    sens.add_girr_curvature(Currency::USD, 50_000.0, 30_000.0)
        .expect("valid GIRR curvature");

    let result = engine.calculate(&sens).expect("calculate");
    let curv = result
        .curvature_by_risk_class
        .get(&FrtbRiskClass::Girr)
        .copied()
        .expect("required FRTB entry");
    assert!(
        (curv - 50_000.0).abs() < 1e-8,
        "GIRR curvature: expected 50K, got {curv}"
    );
}

#[test]
fn with_selection_defaults_each_omitted_list_to_the_full_set() {
    let engine = FrtbSbaEngine::with_selection(None, None).expect("defaults");
    assert_eq!(engine.scenarios(), CorrelationScenario::ALL);
    assert_eq!(engine.risk_classes(), FrtbRiskClass::ALL);

    let engine = FrtbSbaEngine::with_selection(Some(vec![CorrelationScenario::High]), None)
        .expect("one scenario");
    assert_eq!(engine.scenarios(), [CorrelationScenario::High]);
    assert_eq!(engine.risk_classes(), FrtbRiskClass::ALL);

    assert!(FrtbSbaEngine::with_selection(Some(Vec::new()), None).is_err());
}

#[test]
fn scenario_breakdown_reconciles_with_scenario_charges() {
    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 1_000_000.0)
        .expect("valid GIRR delta");
    sens.add_girr_delta(Currency::USD, "USD-OIS", "10Y", -600_000.0)
        .expect("valid GIRR delta");
    sens.add_girr_delta(Currency::EUR, "EUR-ESTR", "5Y", 400_000.0)
        .expect("valid GIRR delta");
    sens.add_equity_delta("AAPL", 1, 250_000.0)
        .expect("valid equity delta");
    sens.add_equity_delta("MSFT", 1, -150_000.0)
        .expect("valid equity delta");
    sens.add_girr_vega(Currency::USD, "1Y", "5Y", 500_000.0)
        .expect("valid GIRR vega");
    sens.add_girr_curvature(Currency::USD, 50_000.0, 30_000.0)
        .expect("valid GIRR curvature");

    let result = FrtbSbaEngine::default().calculate(&sens).expect("engine");

    assert_eq!(result.scenario_breakdown.len(), 3);
    // MAR21.4, .6 and .7 applied offline. GIRR WS in thousands: +1100, -660,
    // +440 (5Y/10Y rho exp(-0.03), cross-currency 50%). Equity WS +13750,
    // -8250 at rho 15%. Absolute USD tolerances cover floating-point aggregation.
    assert_eq!(result.scenario_charges.len(), 3);
    for (scenario, girr, equity, total) in [
        (
            CorrelationScenario::Low,
            786273.5977858676,
            15218461.239560325,
            16554734.837346192,
        ),
        (
            CorrelationScenario::Medium,
            789755.0793046957,
            14936323.175400296,
            16276078.254704991,
        ),
        (
            CorrelationScenario::High,
            793221.2806020776,
            14648752.07995548,
            15991973.360557556,
        ),
    ] {
        let rows = &result.scenario_breakdown[&scenario];
        assert_eq!(rows.delta_by_risk_class.len(), 2);
        assert!((rows.delta_by_risk_class[&FrtbRiskClass::Girr] - girr).abs() < 1e-7);
        assert!((rows.delta_by_risk_class[&FrtbRiskClass::Equity] - equity).abs() < 1e-7);
        assert_eq!(rows.vega_by_risk_class[&FrtbRiskClass::Girr], 500_000.0);
        assert_eq!(rows.curvature_by_risk_class[&FrtbRiskClass::Girr], 50_000.0);
        assert!((result.scenario_charges[&scenario] - total).abs() < 1e-7);
    }
    assert_eq!(result.binding_scenario, CorrelationScenario::Low);
    assert!((result.total - 16554734.837346192).abs() < 1e-7);
    let binding = &result.scenario_breakdown[&result.binding_scenario];
    assert_eq!(binding.delta_by_risk_class, result.delta_by_risk_class);
    assert_eq!(binding.vega_by_risk_class, result.vega_by_risk_class);
    assert_eq!(
        binding.curvature_by_risk_class,
        result.curvature_by_risk_class
    );
    // The scenarios genuinely differ, so the non-binding rows are new information.
    assert_ne!(
        result.scenario_breakdown[&CorrelationScenario::Low].delta_by_risk_class,
        result.scenario_breakdown[&CorrelationScenario::High].delta_by_risk_class
    );

    let json = serde_json::to_string(&result).expect("serialize");
    let back: FrtbSbaResult = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(
        back.scenario_breakdown.keys().collect::<Vec<_>>(),
        result.scenario_breakdown.keys().collect::<Vec<_>>()
    );
}

#[test]
fn one_selected_scenario_charges_what_it_contributes_to_the_full_run() {
    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 1_000_000.0)
        .expect("valid GIRR delta");
    sens.add_equity_delta("AAPL", 1, 250_000.0)
        .expect("valid equity delta");

    let all = FrtbSbaEngine::default()
        .calculate(&sens)
        .expect("all scenarios");
    assert_eq!(all.scenario_charges.len(), 3);

    let high = FrtbSbaEngine::with_selection(Some(vec![CorrelationScenario::High]), None)
        .expect("one scenario")
        .calculate(&sens)
        .expect("high");
    assert_eq!(high.scenario_charges.len(), 1);
    assert_eq!(high.binding_scenario, CorrelationScenario::High);
    // MAR21 weights 1.1 (5Y) and 55 (bucket 1), no default or residual risk.
    assert_eq!(
        all.scenario_charges[&CorrelationScenario::High],
        14_850_000.0
    );
    assert_eq!(all.total, 14_850_000.0);
    assert_eq!(high.total, 14_850_000.0);
}

// Slice 4 regressions: F6, H1, H2, H8

#[test]
fn girr_delta_tenors_public_constant_matches_mar21_42() {
    assert_eq!(
        GIRR_DELTA_TENORS,
        &[
            "0.25Y", "0.5Y", "1Y", "2Y", "3Y", "5Y", "10Y", "15Y", "20Y", "30Y"
        ]
    );
}

#[test]
fn frtb_tenor_grids_and_commodity_spot_0y_enforce_mar21_contracts() {
    let mut sens = FrtbSensitivities::new(Currency::USD);

    // Commodity delta accepts "0Y" spot delivery and computes RW * delta (bucket 2 = 35%).
    sens.add_commodity_delta("WTI", 2, "0Y", "cushing", 10_000.0)
        .expect("commodity 0Y spot must be accepted");
    let spot_res = FrtbSbaEngine::new(
        vec![CorrelationScenario::Medium],
        vec![FrtbRiskClass::Commodity],
    )
    .expect("engine")
    .calculate(&sens)
    .expect("0Y spot calculates");
    assert!((spot_res.total - 350_000.0).abs() < 1e-8);
    assert!(
        sens.add_commodity_delta("WTI", 2, "6M", "cushing", 10_000.0)
            .is_err()
    );

    // CSR delta enforces 5-point MAR21.9-11 grid: accepts 0.5Y, 1Y, 3Y, 5Y, 10Y; rejects 0.25Y, 2Y, 15Y, 0Y.
    for valid in ["0.5Y", "1Y", "3Y", "5Y", "10Y"] {
        let mut s = FrtbSensitivities::new(Currency::USD);
        s.add_csr_nonsec_delta("ACME", 3, valid, "bond", 100.0)
            .expect("valid CSR non-sec tenor");
        s.add_csr_sec_ctp_delta("CTP", 1, valid, "bond", 100.0)
            .expect("valid CSR sec CTP tenor");
        s.add_csr_sec_nonctp_delta("ABS", 1, valid, "bond", 100.0)
            .expect("valid CSR sec non-CTP tenor");
    }
    for bad in ["0Y", "0.25Y", "2Y", "15Y", "20Y", "30Y"] {
        let mut s = FrtbSensitivities::new(Currency::USD);
        assert!(
            s.add_csr_nonsec_delta("ACME", 3, bad, "bond", 100.0)
                .is_err()
        );
        assert!(
            s.add_csr_sec_ctp_delta("CTP", 1, bad, "bond", 100.0)
                .is_err()
        );
        assert!(
            s.add_csr_sec_nonctp_delta("ABS", 1, bad, "bond", 100.0)
                .is_err()
        );
        assert!(s.csr_nonsec_delta.is_empty());
        assert!(s.csr_sec_ctp_delta.is_empty());
        assert!(s.csr_sec_nonctp_delta.is_empty());
    }

    // Vega enforces 5-point MAR21.8(4) grid across all 7 risk classes.
    for bad in ["0Y", "0.25Y", "2Y", "15Y", "30Y"] {
        let mut s = FrtbSensitivities::new(Currency::USD);
        assert!(s.add_girr_vega(Currency::USD, bad, "5Y", 100.0).is_err());
        assert!(s.add_girr_vega(Currency::USD, "1Y", bad, 100.0).is_err());
        assert!(s.add_csr_nonsec_vega("ACME", 3, bad, 100.0).is_err());
        assert!(s.add_csr_sec_ctp_vega("CTP", 1, bad, 100.0).is_err());
        assert!(s.add_csr_sec_nonctp_vega("ABS", 1, bad, 100.0).is_err());
        assert!(s.add_equity_vega("AAPL", 1, bad, 100.0).is_err());
        assert!(s.add_commodity_vega("WTI", 2, bad, 100.0).is_err());
        assert!(
            s.add_fx_vega(Currency::EUR, Currency::USD, bad, 100.0)
                .is_err()
        );
    }

    // GIRR delta still rejects "0Y".
    let mut girr_zero = FrtbSensitivities::new(Currency::USD);
    assert!(
        girr_zero
            .add_girr_delta(Currency::USD, "USD-OIS", "0Y", 100.0)
            .is_err()
    );
}

#[test]
fn frtb_fx_validation_rejects_self_pairs_and_reciprocal_pairs_atomically() {
    let mut sens = FrtbSensitivities::new(Currency::USD);

    // Self-pairs rejected across delta, vega, and curvature.
    assert!(
        sens.add_fx_delta(Currency::USD, Currency::USD, 100.0)
            .is_err()
    );
    assert!(
        sens.add_fx_vega(Currency::USD, Currency::USD, "1Y", 100.0)
            .is_err()
    );
    assert!(
        sens.add_fx_curvature(Currency::USD, Currency::USD, 10.0, -5.0)
            .is_err()
    );
    assert!(sens.fx_delta.is_empty());
    assert!(sens.fx_vega.is_empty());
    assert!(sens.fx_curvature.is_empty());

    // Reciprocal pairs rejected atomically across delta, vega (even different maturities), and curvature.
    sens.add_fx_delta(Currency::EUR, Currency::USD, 100.0)
        .expect("EUR/USD delta");
    assert!(
        sens.add_fx_delta(Currency::USD, Currency::EUR, 50.0)
            .is_err()
    );
    assert_eq!(sens.fx_delta.len(), 1);
    assert_eq!(sens.fx_delta[&(Currency::EUR, Currency::USD)], 100.0);

    sens.add_fx_vega(Currency::EUR, Currency::USD, "1Y", 200.0)
        .expect("EUR/USD 1Y vega");
    assert!(
        sens.add_fx_vega(Currency::USD, Currency::EUR, "5Y", 50.0)
            .is_err()
    );
    assert_eq!(sens.fx_vega.len(), 1);

    sens.add_fx_curvature(Currency::EUR, Currency::USD, 20.0, -10.0)
        .expect("EUR/USD curvature");
    assert!(
        sens.add_fx_curvature(Currency::USD, Currency::EUR, 5.0, -2.0)
            .is_err()
    );
    assert_eq!(sens.fx_curvature.len(), 1);

    // Direct map mutation bypassing add_* is still caught by validate() and calculate().
    let mut direct = FrtbSensitivities::new(Currency::USD);
    direct
        .fx_delta
        .insert((Currency::EUR, Currency::USD), 100.0);
    direct.fx_delta.insert((Currency::USD, Currency::EUR), 50.0);
    assert!(direct.validate().is_err());
    assert!(FrtbSbaEngine::default().calculate(&direct).is_err());

    // Atomic overflow check: overflowing sum leaves prior value untouched.
    let mut overflow_sum = FrtbSensitivities::new(Currency::USD);
    overflow_sum
        .add_equity_delta("AAPL", 1, 1e308)
        .expect("first finite");
    assert!(overflow_sum.add_equity_delta("AAPL", 1, 1e308).is_err());
    assert_eq!(overflow_sum.equity_delta[&("AAPL".to_string(), 1)], 1e308);
}

#[test]
fn frtb_engine_handles_fx_1e200_scaling_and_rejects_overflow_as_validation_error() {
    let engine = FrtbSbaEngine::default();

    // FX delta at 1e200 must scale cleanly without intermediate ws*ws overflow:
    // WS = (+1.5e201, -1.5e201); medium rho=0.60 => sqrt(0.4 * 2 * (1.5e201)^2) = 1.5e201 * sqrt(0.8).
    let mut fx_huge = FrtbSensitivities::new(Currency::USD);
    fx_huge
        .add_fx_delta(Currency::EUR, Currency::USD, 1e200)
        .expect("EUR/USD");
    fx_huge
        .add_fx_delta(Currency::GBP, Currency::USD, -1e200)
        .expect("GBP/USD");
    let res = FrtbSbaEngine::new(vec![CorrelationScenario::Medium], vec![FrtbRiskClass::Fx])
        .expect("engine")
        .calculate(&fx_huge)
        .expect("scaled FX 1e200 must succeed");
    let expected = 1.341_640_786_499_873_8e201;
    assert!(
        res.total.is_finite() && (res.total - expected).abs() / expected < 1e-13,
        "FX 1e200 total={}",
        res.total
    );

    // 1. Delta overflow (1e308 * RW 15.0 -> +Inf).
    let mut fx_ovf = FrtbSensitivities::new(Currency::USD);
    fx_ovf
        .add_fx_delta(Currency::EUR, Currency::USD, 1e308)
        .expect("valid input");
    assert!(engine.calculate(&fx_ovf).is_err());

    // 2. Other-bucket equity curvature overflow (2 * 1e308 > f64::MAX).
    let mut cvr_ovf = FrtbSensitivities::new(Currency::USD);
    cvr_ovf
        .add_equity_curvature("A", 11, 1e308, 0.0)
        .expect("valid");
    cvr_ovf
        .add_equity_curvature("B", 11, 1e308, 0.0)
        .expect("valid");
    assert!(engine.calculate(&cvr_ovf).is_err());

    // 3. DRC overflow (2 * 1e308 subordinated long positions).
    let mut drc_ovf = FrtbSensitivities::new(Currency::USD);
    drc_ovf
        .add_drc_position(DrcPosition {
            maturity_years: 1.0,
            issuer: "ISS1".into(),
            jtd_amount: 1e308,
            rating_bucket: 9,
            sector: DrcSector::Corporate,
            seniority: DrcSeniority::Subordinated,
            pnl_adjustment: 0.0,
        })
        .expect("valid");
    drc_ovf
        .add_drc_position(DrcPosition {
            maturity_years: 1.0,
            issuer: "ISS2".into(),
            jtd_amount: 1e308,
            rating_bucket: 9,
            sector: DrcSector::Corporate,
            seniority: DrcSeniority::Subordinated,
            pnl_adjustment: 0.0,
        })
        .expect("valid");
    assert!(engine.calculate(&drc_ovf).is_err());

    // 4. RRAO overflow (200 * 1e308 * 0.01 = 2e308 > f64::MAX).
    let mut rrao_ovf = FrtbSensitivities::new(Currency::USD);
    for i in 0..200 {
        rrao_ovf
            .add_rrao_position(&format!("EX{i}"), 1e308, true)
            .expect("valid");
    }
    assert!(engine.calculate(&rrao_ovf).is_err());
}

#[test]
fn frtb_wire_rejects_duplicate_keys_across_all_24_keyed_maps() {
    let mut full = FrtbSensitivities::new(Currency::USD);
    full.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 10.0)
        .expect("girr_delta");
    full.add_girr_inflation_delta(Currency::USD, 10.0)
        .expect("girr_inflation_delta");
    full.add_girr_xccy_basis_delta(Currency::EUR, 10.0)
        .expect("girr_xccy_basis_delta");
    full.add_girr_vega(Currency::USD, "1Y", "5Y", 10.0)
        .expect("girr_vega");
    full.add_girr_curvature(Currency::USD, 10.0, -5.0)
        .expect("girr_curvature");
    full.add_csr_nonsec_delta("ACME", 3, "5Y", "bond", 10.0)
        .expect("csr_nonsec_delta");
    full.add_csr_nonsec_vega("ACME", 3, "1Y", 10.0)
        .expect("csr_nonsec_vega");
    full.add_csr_nonsec_curvature("ACME", 3, 10.0, -5.0)
        .expect("csr_nonsec_curvature");
    full.add_csr_sec_ctp_delta("CTP", 1, "5Y", "bond", 10.0)
        .expect("csr_sec_ctp_delta");
    full.add_csr_sec_ctp_vega("CTP", 1, "1Y", 10.0)
        .expect("csr_sec_ctp_vega");
    full.add_csr_sec_ctp_curvature("CTP", 1, 10.0, -5.0)
        .expect("csr_sec_ctp_curvature");
    full.add_csr_sec_nonctp_delta("ABS", 1, "5Y", "bond", 10.0)
        .expect("csr_sec_nonctp_delta");
    full.add_csr_sec_nonctp_vega("ABS", 1, "1Y", 10.0)
        .expect("csr_sec_nonctp_vega");
    full.add_csr_sec_nonctp_curvature("ABS", 1, 10.0, -5.0)
        .expect("csr_sec_nonctp_curvature");
    full.add_equity_delta("AAPL", 1, 10.0)
        .expect("equity_delta");
    full.add_equity_repo_delta("AAPL", 1, 10.0)
        .expect("equity_repo_delta");
    full.add_equity_vega("AAPL", 1, "1Y", 10.0)
        .expect("equity_vega");
    full.add_equity_curvature("AAPL", 1, 10.0, -5.0)
        .expect("equity_curvature");
    full.add_commodity_delta("WTI", 2, "1Y", "cushing", 10.0)
        .expect("commodity_delta");
    full.add_commodity_vega("WTI", 2, "1Y", 10.0)
        .expect("commodity_vega");
    full.add_commodity_curvature("WTI", 2, 10.0, -5.0)
        .expect("commodity_curvature");
    full.add_fx_delta(Currency::EUR, Currency::USD, 10.0)
        .expect("fx_delta");
    full.add_fx_vega(Currency::EUR, Currency::USD, "1Y", 10.0)
        .expect("fx_vega");
    full.add_fx_curvature(Currency::EUR, Currency::USD, 10.0, -5.0)
        .expect("fx_curvature");

    let base_doc = serde_json::to_value(&full).expect("serialize");
    let map_fields = [
        "girr_delta",
        "girr_inflation_delta",
        "girr_xccy_basis_delta",
        "girr_vega",
        "girr_curvature",
        "csr_nonsec_delta",
        "csr_nonsec_vega",
        "csr_nonsec_curvature",
        "csr_sec_ctp_delta",
        "csr_sec_ctp_vega",
        "csr_sec_ctp_curvature",
        "csr_sec_nonctp_delta",
        "csr_sec_nonctp_vega",
        "csr_sec_nonctp_curvature",
        "equity_delta",
        "equity_repo_delta",
        "equity_vega",
        "equity_curvature",
        "commodity_delta",
        "commodity_vega",
        "commodity_curvature",
        "fx_delta",
        "fx_vega",
        "fx_curvature",
    ];
    assert_eq!(map_fields.len(), 24);
    for field in map_fields {
        let mut doc = base_doc.clone();
        let arr = doc[field].as_array_mut().expect("array field");
        arr.push(arr[0].clone());
        let err = serde_json::from_value::<FrtbSensitivities>(doc)
            .expect_err(&format!("duplicate in {field} must fail"));
        assert!(
            err.to_string().contains(&format!("duplicate FRTB {field}")),
            "unexpected error for {field}: {err}"
        );
    }
}
