//! Deterministic regulatory-margin wire-format tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_margin::regulatory::frtb::{
    DrcPosition, DrcSector, DrcSeniority, FrtbSbaEngine, FrtbSensitivities, RraoPosition,
};
use std::hash::Hash;

fn insert_entries<K, V>(
    map: &mut finstack_quant_core::FxHashMap<K, V>,
    mut entries: [(K, V); 2],
    reverse: bool,
) where
    K: Eq + Hash,
{
    if reverse {
        entries.reverse();
    }
    map.extend(entries);
}

fn sample_sensitivities(reverse: bool) -> FrtbSensitivities {
    let mut sensitivities = FrtbSensitivities::new(Currency::USD);
    insert_entries(
        &mut sensitivities.girr_delta,
        [
            ((Currency::USD, "USD-OIS".into(), "10Y".to_string()), 125.0),
            ((Currency::EUR, "EUR-ESTR".into(), "2Y".to_string()), -40.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.girr_inflation_delta,
        [(Currency::USD, 10.0), (Currency::EUR, 11.0)],
        reverse,
    );
    insert_entries(
        &mut sensitivities.girr_xccy_basis_delta,
        [(Currency::USD, 12.0), (Currency::EUR, 13.0)],
        reverse,
    );
    insert_entries(
        &mut sensitivities.girr_vega,
        [
            ((Currency::USD, "1Y".to_string(), "10Y".to_string()), 14.0),
            ((Currency::EUR, "0.5Y".to_string(), "3Y".to_string()), 15.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.girr_curvature,
        [
            (Currency::USD, (16.0, -16.0)),
            (Currency::EUR, (17.0, -17.0)),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_nonsec_delta,
        [
            (
                ("ZETA".to_string(), 3, "5Y".to_string(), "basis".to_string()),
                18.0,
            ),
            (
                (
                    "ALPHA".to_string(),
                    1,
                    "3Y".to_string(),
                    "basis".to_string(),
                ),
                19.0,
            ),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_nonsec_vega,
        [
            (("ZETA".to_string(), 3, "1Y".to_string()), 20.0),
            (("ALPHA".to_string(), 1, "0.5Y".to_string()), 21.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_nonsec_curvature,
        [
            (("ZETA".to_string(), 3), (22.0, -22.0)),
            (("ALPHA".to_string(), 1), (23.0, -23.0)),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_sec_ctp_delta,
        [
            (
                (
                    "CTP_Z".to_string(),
                    4,
                    "5Y".to_string(),
                    "basis".to_string(),
                ),
                24.0,
            ),
            (
                (
                    "CTP_A".to_string(),
                    2,
                    "3Y".to_string(),
                    "basis".to_string(),
                ),
                25.0,
            ),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_sec_ctp_vega,
        [
            (("CTP_Z".to_string(), 4, "1Y".to_string()), 26.0),
            (("CTP_A".to_string(), 2, "0.5Y".to_string()), 27.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_sec_ctp_curvature,
        [
            (("CTP_Z".to_string(), 4), (28.0, -28.0)),
            (("CTP_A".to_string(), 2), (29.0, -29.0)),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_sec_nonctp_delta,
        [
            (
                (
                    "NCTP_Z".to_string(),
                    5,
                    "5Y".to_string(),
                    "basis".to_string(),
                ),
                30.0,
            ),
            (
                (
                    "NCTP_A".to_string(),
                    2,
                    "3Y".to_string(),
                    "basis".to_string(),
                ),
                31.0,
            ),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_sec_nonctp_vega,
        [
            (("NCTP_Z".to_string(), 5, "1Y".to_string()), 32.0),
            (("NCTP_A".to_string(), 2, "0.5Y".to_string()), 33.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.csr_sec_nonctp_curvature,
        [
            (("NCTP_Z".to_string(), 5), (34.0, -34.0)),
            (("NCTP_A".to_string(), 2), (35.0, -35.0)),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.equity_delta,
        [
            (("MSFT".to_string(), 11), 36.0),
            (("AAPL".to_string(), 10), 37.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.equity_vega,
        [
            (("MSFT".to_string(), 11, "1Y".to_string()), 38.0),
            (("AAPL".to_string(), 10, "0.5Y".to_string()), 39.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.equity_curvature,
        [
            (("MSFT".to_string(), 11), (40.0, -40.0)),
            (("AAPL".to_string(), 10), (41.0, -41.0)),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.commodity_delta,
        [
            (
                (
                    "Power".to_string(),
                    2,
                    "1Y".to_string(),
                    "basis".to_string(),
                ),
                42.0,
            ),
            (
                (
                    "Crude".to_string(),
                    1,
                    "0.5Y".to_string(),
                    "basis".to_string(),
                ),
                43.0,
            ),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.commodity_vega,
        [
            (("Power".to_string(), 2, "1Y".to_string()), 44.0),
            (("Crude".to_string(), 1, "0.5Y".to_string()), 45.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.commodity_curvature,
        [
            (("Power".to_string(), 2), (46.0, -46.0)),
            (("Crude".to_string(), 1), (47.0, -47.0)),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.fx_delta,
        [
            ((Currency::USD, Currency::JPY), 48.0),
            ((Currency::EUR, Currency::USD), 49.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.fx_vega,
        [
            ((Currency::USD, Currency::JPY, "1Y".to_string()), 50.0),
            ((Currency::EUR, Currency::USD, "0.5Y".to_string()), 51.0),
        ],
        reverse,
    );
    insert_entries(
        &mut sensitivities.fx_curvature,
        [
            ((Currency::USD, Currency::JPY), (52.0, -52.0)),
            ((Currency::EUR, Currency::USD), (53.0, -53.0)),
        ],
        reverse,
    );
    sensitivities.drc_positions.push(DrcPosition {
        maturity_years: 1.0,
        issuer: "ACME".to_string(),
        jtd_amount: 1_000_000.0,
        rating_bucket: 4,
        sector: DrcSector::Corporate,
        seniority: DrcSeniority::SeniorUnsecured,
        pnl_adjustment: -10_000.0,
    });
    sensitivities.rrao_exotic_notionals.push(RraoPosition {
        instrument_id: "EXOTIC_1".to_string(),
        notional: 2_000_000.0,
        is_exotic: true,
    });
    sensitivities
}

#[test]
fn non_empty_frtb_sensitivities_roundtrip_deterministically() {
    let first = sample_sensitivities(false);
    let second = sample_sensitivities(true);

    let first_json = serde_json::to_vec(&first).expect("non-empty FRTB sensitivities serialize");
    let second_json = serde_json::to_vec(&second).expect("reverse insertion order serializes");

    assert_eq!(first_json, second_json);
    let restored: FrtbSensitivities =
        serde_json::from_slice(&first_json).expect("FRTB sensitivities deserialize");
    assert_eq!(restored, first);
}

#[test]
fn frtb_sensitivity_maps_reject_object_shapes() {
    let mut invalid = serde_json::to_value(FrtbSensitivities::new(Currency::USD))
        .expect("empty FRTB sensitivities serialize");
    invalid["girr_delta"] = serde_json::json!({});

    let error = serde_json::from_value::<FrtbSensitivities>(invalid)
        .expect_err("FRTB sensitivity collections must be arrays");
    assert!(error.to_string().contains("sequence"));
}

#[test]
fn frtb_sensitivities_deserialize_validates_entries() {
    let mut invalid = serde_json::to_value(FrtbSensitivities::new(Currency::USD))
        .expect("empty FRTB sensitivities serialize");
    invalid["girr_vega"] = serde_json::json!([["USD", "6M", "2Y", 10.0]]);

    let error = serde_json::from_value::<FrtbSensitivities>(invalid)
        .expect_err("FRTB sensitivities deserialize must reject invalid tenors");
    assert!(error.to_string().contains("unknown tenor '6M'"));
}

#[test]
fn frtb_sba_engine_charges_are_bit_deterministic_across_insertion_orders() {
    let first = sample_sensitivities(false);
    let second = sample_sensitivities(true);

    let engine = FrtbSbaEngine::default();
    let res_a = engine.calculate(&first).expect("forward calculates");
    let res_b = engine.calculate(&second).expect("reverse calculates");

    assert_eq!(res_a.total.to_bits(), res_b.total.to_bits());
    assert_eq!(res_a.drc.to_bits(), res_b.drc.to_bits());
    assert_eq!(res_a.rrao.to_bits(), res_b.rrao.to_bits());
    assert_eq!(res_a.binding_scenario, res_b.binding_scenario);
    assert_eq!(res_a.scenario_charges.len(), res_b.scenario_charges.len());
    for (scenario, val_a) in &res_a.scenario_charges {
        assert_eq!(val_a.to_bits(), res_b.scenario_charges[scenario].to_bits());
    }
    for (scenario, bd_a) in &res_a.scenario_breakdown {
        let bd_b = &res_b.scenario_breakdown[scenario];
        for (rc, v) in &bd_a.delta_by_risk_class {
            assert_eq!(v.to_bits(), bd_b.delta_by_risk_class[rc].to_bits());
        }
        for (rc, v) in &bd_a.vega_by_risk_class {
            assert_eq!(v.to_bits(), bd_b.vega_by_risk_class[rc].to_bits());
        }
        for (rc, v) in &bd_a.curvature_by_risk_class {
            assert_eq!(v.to_bits(), bd_b.curvature_by_risk_class[rc].to_bits());
        }
    }
}

#[test]
fn frtb_drc_and_rrao_are_bit_invariant_across_half_ulp_permutations() {
    let half_ulp = 2.0_f64.powi(-53);
    let tail = 2.0_f64.powi(-106);
    let terms = [1.0, half_ulp, tail, tail, tail];
    let engine = FrtbSbaEngine::default();

    // DRC same-obligor longs: exact sum 1 + 2^-53 + 3*2^-106 rounds to 0x3ff0_0000_0000_0001.
    let make_drc_long = |values: &[f64]| {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        for &jtd in values {
            sens.add_drc_position(DrcPosition {
                issuer: "CO".to_string(),
                jtd_amount: jtd,
                rating_bucket: 9,
                sector: DrcSector::Corporate,
                seniority: DrcSeniority::Subordinated,
                maturity_years: 1.0,
                pnl_adjustment: 0.0,
            })
            .expect("valid DRC position");
        }
        sens
    };
    let mut rev_terms = terms;
    rev_terms.reverse();
    let drc_long_fwd = engine
        .calculate(&make_drc_long(&terms))
        .expect("DRC long forward");
    let drc_long_rev = engine
        .calculate(&make_drc_long(&rev_terms))
        .expect("DRC long reverse");
    assert_eq!(drc_long_fwd.drc.to_bits(), 0x3ff0_0000_0000_0001_u64);
    assert_eq!(drc_long_fwd.drc.to_bits(), drc_long_rev.drc.to_bits());
    assert_eq!(drc_long_fwd.total.to_bits(), drc_long_rev.total.to_bits());

    // DRC same-obligor shorts against a 2.0 long: short sum = 1 + 2^-52, net remaining = 1 - 2^-52.
    let make_drc_short = |values: &[f64]| {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        sens.add_drc_position(DrcPosition {
            issuer: "CO".to_string(),
            jtd_amount: 2.0,
            rating_bucket: 9,
            sector: DrcSector::Corporate,
            seniority: DrcSeniority::Subordinated,
            maturity_years: 1.0,
            pnl_adjustment: 0.0,
        })
        .expect("valid DRC long");
        for &jtd in values {
            sens.add_drc_position(DrcPosition {
                issuer: "CO".to_string(),
                jtd_amount: -jtd,
                rating_bucket: 9,
                sector: DrcSector::Corporate,
                seniority: DrcSeniority::Subordinated,
                maturity_years: 1.0,
                pnl_adjustment: 0.0,
            })
            .expect("valid DRC short");
        }
        sens
    };
    let drc_short_fwd = engine
        .calculate(&make_drc_short(&terms))
        .expect("DRC short forward");
    let drc_short_rev = engine
        .calculate(&make_drc_short(&rev_terms))
        .expect("DRC short reverse");
    assert_eq!(drc_short_fwd.drc.to_bits(), 0x3fef_ffff_ffff_fffe_u64);
    assert_eq!(drc_short_fwd.drc.to_bits(), drc_short_rev.drc.to_bits());

    // Precomputed offline exotic RRAO notionals (1% weight => exact sum rounds to 0x3ff0_0000_0000_0001).
    const RRAO_NOTIONALS: [f64; 5] = [
        100.0_f64,
        1.110_223_024_625_156_5e-14_f64,
        1.232_595_164_407_831e-30_f64,
        1.232_595_164_407_831e-30_f64,
        1.232_595_164_407_831e-30_f64,
    ];
    let mut rev_rrao_notionals = RRAO_NOTIONALS;
    rev_rrao_notionals.reverse();
    let make_rrao = |values: &[f64]| {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        for (idx, &notional) in values.iter().enumerate() {
            sens.add_rrao_position(&format!("EXOTIC_{idx}"), notional, true)
                .expect("valid RRAO position");
        }
        sens
    };
    let rrao_fwd = engine
        .calculate(&make_rrao(&RRAO_NOTIONALS))
        .expect("RRAO forward");
    let rrao_rev = engine
        .calculate(&make_rrao(&rev_rrao_notionals))
        .expect("RRAO reverse");
    assert_eq!(rrao_fwd.rrao.to_bits(), 0x3ff0_0000_0000_0001_u64);
    assert_eq!(rrao_fwd.rrao.to_bits(), rrao_rev.rrao.to_bits());
    assert_eq!(rrao_fwd.total.to_bits(), rrao_rev.total.to_bits());
}

#[test]
fn sa_ccr_slice_reductions_are_bit_invariant_across_half_ulp_permutations() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_margin::regulatory::sa_ccr::{
        SaCcrAssetClass, SaCcrEngine, SaCcrNettingSetConfig, SaCcrSupervisoryCategory, SaCcrTrade,
    };
    use finstack_quant_margin::types::NettingSetId;
    use time::Duration;

    let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("valid date");
    let one_year = Date::from_calendar_date(2026, time::Month::January, 15).expect("valid date");
    let cfg =
        SaCcrNettingSetConfig::unmargined(NettingSetId::bilateral("BANK_A", "CSA-DET"), 0.0, as_of);
    let engine = SaCcrEngine::default();
    let half_ulp = 2.0_f64.powi(-53);
    let tail = 2.0_f64.powi(-106);
    let terms = [1.0, half_ulp, tail, tail, tail];

    // 1. IR same-HS / same-bucket half-ULP add-on.
    // Offline-computed notionals so d_i = notional * sd_expm1(0, 1y) straddles
    // 1 + 2^-53 + 7 * 2^-105, yielding exact nearest add-on
    // 0.005 * (1 + 2^-52) = 0x3f74_7ae1_47ae_147c.
    let ir_notionals = [
        1.025_208_324_653_294_4_f64,
        2.276_419_774_134_94e-16_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
        2.527_333_646_956_608_6e-32_f64,
    ];
    let ir_fwd: Vec<SaCcrTrade> = ir_notionals
        .iter()
        .enumerate()
        .map(|(i, &notional)| SaCcrTrade {
            trade_id: format!("IR_{i}"),
            asset_class: SaCcrAssetClass::InterestRate,
            notional,
            start_date: as_of,
            end_date: one_year,
            underlier: "USD".to_string(),
            hedging_set: "USD".to_string(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        })
        .collect();
    let mut ir_rev = ir_fwd.clone();
    ir_rev.reverse();
    let res_ir_fwd = engine.calculate_ead(&ir_fwd, &cfg).expect("IR forward");
    let res_ir_rev = engine.calculate_ead(&ir_rev, &cfg).expect("IR reverse");
    assert_eq!(
        res_ir_fwd.add_on_aggregate.to_bits(),
        0x3f74_7ae1_47ae_147c_u64
    );
    assert_eq!(
        res_ir_fwd.add_on_aggregate.to_bits(),
        res_ir_rev.add_on_aggregate.to_bits()
    );
    assert_eq!(res_ir_fwd.ead.to_bits(), res_ir_rev.ead.to_bits());

    // 2. Non-IR FX same-underlier half-ULP add-on (precomputed offline notionals; 4% SF => 0x3ff0_0000_0000_0001).
    const FX_NOTIONALS: [f64; 5] = [
        25.0_f64,
        2.775_557_561_562_891_4e-15_f64,
        3.081_487_911_019_577_4e-31_f64,
        3.081_487_911_019_577_4e-31_f64,
        3.081_487_911_019_577_4e-31_f64,
    ];
    let fx_fwd: Vec<SaCcrTrade> = FX_NOTIONALS
        .iter()
        .enumerate()
        .map(|(i, &notional)| SaCcrTrade {
            trade_id: format!("FX_{i}"),
            asset_class: SaCcrAssetClass::Fx,
            notional,
            start_date: as_of,
            end_date: one_year,
            underlier: "EURUSD".to_string(),
            hedging_set: "EURUSD".to_string(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        })
        .collect();
    let mut fx_rev = fx_fwd.clone();
    fx_rev.reverse();
    let res_fx_fwd = engine.calculate_ead(&fx_fwd, &cfg).expect("FX forward");
    let res_fx_rev = engine.calculate_ead(&fx_rev, &cfg).expect("FX reverse");
    assert_eq!(
        res_fx_fwd.add_on_aggregate.to_bits(),
        0x3ff0_0000_0000_0001_u64
    );
    assert_eq!(
        res_fx_fwd.add_on_aggregate.to_bits(),
        res_fx_rev.add_on_aggregate.to_bits()
    );
    assert_eq!(res_fx_fwd.ead.to_bits(), res_fx_rev.ead.to_bits());

    // 3. Non-IR Equity same-underlier half-ULP add-on (precomputed offline notionals; 32% SF => 0x3ff0_0000_0000_0001).
    const EQUITY_NOTIONALS: [f64; 5] = [
        3.125_f64,
        3.469_446_951_953_614e-16_f64,
        3.851_859_888_774_471_7e-32_f64,
        3.851_859_888_774_471_7e-32_f64,
        3.851_859_888_774_471_7e-32_f64,
    ];
    let eq_fwd: Vec<SaCcrTrade> = EQUITY_NOTIONALS
        .iter()
        .enumerate()
        .map(|(i, &notional)| SaCcrTrade {
            trade_id: format!("EQ_{i}"),
            asset_class: SaCcrAssetClass::Equity,
            notional,
            start_date: as_of,
            end_date: one_year,
            underlier: "AAPL".to_string(),
            hedging_set: "EQ".to_string(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
            supervisory_category: Some(SaCcrSupervisoryCategory::EquitySingleName),
            option_maturity_date: None,
        })
        .collect();
    let mut eq_rev = eq_fwd.clone();
    eq_rev.reverse();
    let res_eq_fwd = engine.calculate_ead(&eq_fwd, &cfg).expect("Equity forward");
    let res_eq_rev = engine.calculate_ead(&eq_rev, &cfg).expect("Equity reverse");
    assert_eq!(
        res_eq_fwd.add_on_aggregate.to_bits(),
        0x3ff0_0000_0000_0001_u64
    );
    assert_eq!(
        res_eq_fwd.add_on_aggregate.to_bits(),
        res_eq_rev.add_on_aggregate.to_bits()
    );
    assert_eq!(res_eq_fwd.ead.to_bits(), res_eq_rev.ead.to_bits());

    // 4. Replacement Cost V - C half-ULP MtM sum.
    let rc_fwd: Vec<SaCcrTrade> = terms
        .iter()
        .enumerate()
        .map(|(i, &mtm)| SaCcrTrade {
            trade_id: format!("RC_{i}"),
            asset_class: SaCcrAssetClass::Fx,
            notional: 1.0,
            start_date: as_of,
            end_date: one_year,
            underlier: format!("PAIR{i}"),
            hedging_set: format!("PAIR{i}"),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        })
        .collect();
    let mut rc_rev = rc_fwd.clone();
    rc_rev.reverse();
    let res_rc_fwd = engine.calculate_ead(&rc_fwd, &cfg).expect("RC forward");
    let res_rc_rev = engine.calculate_ead(&rc_rev, &cfg).expect("RC reverse");
    assert_eq!(res_rc_fwd.rc.to_bits(), 0x3ff0_0000_0000_0001_u64);
    assert_eq!(res_rc_fwd.rc.to_bits(), res_rc_rev.rc.to_bits());
    assert_eq!(res_rc_fwd.ead.to_bits(), res_rc_rev.ead.to_bits());

    // 5. PFE V - C half-ULP negative MtM sum (multiplier & PFE).
    // Offline reference: add_on = 5 * 0.04 = 0.2, V - C = -1.0,
    // multiplier = 0.05 + 0.95 * exp(-1 / (2 * 0.95 * 0.2)) = 0.1183665067446368,
    // PFE = 0.2 * multiplier = 0.023673301348927363.
    let pfe_fwd: Vec<SaCcrTrade> = terms
        .iter()
        .enumerate()
        .map(|(i, &v)| SaCcrTrade {
            trade_id: format!("PFE_{i}"),
            asset_class: SaCcrAssetClass::Fx,
            notional: 1.0,
            start_date: as_of,
            end_date: one_year,
            underlier: format!("PAIR{i}"),
            hedging_set: format!("PAIR{i}"),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: -v,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        })
        .collect();
    let mut pfe_rev = pfe_fwd.clone();
    pfe_rev.reverse();
    let res_pfe_fwd = engine.calculate_ead(&pfe_fwd, &cfg).expect("PFE forward");
    let res_pfe_rev = engine.calculate_ead(&pfe_rev, &cfg).expect("PFE reverse");
    assert_eq!(
        res_pfe_fwd.multiplier.to_bits(),
        res_pfe_rev.multiplier.to_bits()
    );
    assert_eq!(res_pfe_fwd.pfe.to_bits(), res_pfe_rev.pfe.to_bits());
    assert_eq!(res_pfe_fwd.ead.to_bits(), res_pfe_rev.ead.to_bits());
    assert!(
        (res_pfe_fwd.multiplier - 0.118_366_506_744_636_8).abs() < 1e-14,
        "multiplier={}",
        res_pfe_fwd.multiplier
    );
    assert!(
        (res_pfe_fwd.pfe - 0.023_673_301_348_927_363).abs() < 1e-14,
        "pfe={}",
        res_pfe_fwd.pfe
    );

    // 6. Unmargined mixed-maturity reporting maturity_factor.
    // Offline reference: mean([180, 120, 90, 45, 30]) / 365 = 93 / 365 -> sqrt(93 / 365) = 0.5047717509409032.
    let mf_days = [180_i64, 120, 90, 45, 30];
    let mf_fwd: Vec<SaCcrTrade> = mf_days
        .iter()
        .enumerate()
        .map(|(i, &days)| SaCcrTrade {
            trade_id: format!("MF_{i}"),
            asset_class: SaCcrAssetClass::Fx,
            notional: 100.0,
            start_date: as_of,
            end_date: as_of + Duration::days(days),
            underlier: format!("PAIR{i}"),
            hedging_set: format!("PAIR{i}"),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        })
        .collect();
    let mut mf_rev = mf_fwd.clone();
    mf_rev.reverse();
    let res_mf_fwd = engine.calculate_ead(&mf_fwd, &cfg).expect("MF forward");
    let res_mf_rev = engine.calculate_ead(&mf_rev, &cfg).expect("MF reverse");
    assert_eq!(
        res_mf_fwd.maturity_factor.to_bits(),
        res_mf_rev.maturity_factor.to_bits()
    );
    assert!(
        (res_mf_fwd.maturity_factor - 0.504_771_750_940_903_2).abs() < 1e-14,
        "maturity_factor={}",
        res_mf_fwd.maturity_factor
    );
}

#[test]
fn schedule_im_netting_set_is_bit_invariant_across_half_ulp_permutations() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::Money;
    use finstack_quant_margin::calculators::im::{
        BCBS_IOSCO_SCHEDULE_ID, ScheduleAssetClass, ScheduleImCalculator, ScheduleNettingPosition,
    };

    let calc =
        ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID).expect("registry schedule");
    let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("valid date");

    // Case A: gross_by_class half-ULP (precomputed offline 10Y IR notionals; 4% schedule weight, NGR = 1.0).
    // Exact Decimal sum is 2^53 + 1 + 6e-16 -> 9_007_199_254_740_993 USD (no f64 $1 rounding drift).
    const SCHEDULE_GROSS_NOTIONALS: [f64; 8] = [
        225_179_981_368_524_800.0_f64,
        25.0_f64,
        2.5e-15_f64,
        2.5e-15_f64,
        2.5e-15_f64,
        2.5e-15_f64,
        2.5e-15_f64,
        2.5e-15_f64,
    ];
    let gross_fwd: Vec<_> = SCHEDULE_GROSS_NOTIONALS
        .iter()
        .map(|&notional| {
            ScheduleNettingPosition::new(
                Money::new(100.0, Currency::USD).expect("mtm"),
                Money::new(notional, Currency::USD).expect("notional"),
                ScheduleAssetClass::InterestRate,
                10.0,
            )
        })
        .collect();
    let mut gross_rev = gross_fwd.clone();
    gross_rev.reverse();
    let im_gross_fwd = calc
        .calculate_netting_set_with_ngr(&gross_fwd, as_of)
        .expect("gross forward")
        .expect("some IM");
    let im_gross_rev = calc
        .calculate_netting_set_with_ngr(&gross_rev, as_of)
        .expect("gross reverse")
        .expect("some IM");
    let expected_gross = Money::from((9_007_199_254_740_993_i64, Currency::USD));
    assert_eq!(im_gross_fwd.amount, expected_gross);
    assert_eq!(im_gross_fwd.amount, im_gross_rev.amount);
    assert_eq!(im_gross_fwd.breakdown, im_gross_rev.breakdown);

    // Case B: mtms / positive_mtms exact Decimal summation via NGR.
    // 9 equity positions of 100_000 (15% rate => 135_000 gross);
    // positive_mtm = 9_007_199_254_740_994, signed_mtm = 4_503_599_627_370_497 => NGR = 0.5 => reduction = 0.7 => IM = 94_500.
    const NGR_POSITIVE_MTMS: [f64; 8] = [
        9_007_199_254_740_992.0_f64,
        2.0_f64,
        1e-16_f64,
        1e-16_f64,
        1e-16_f64,
        1e-16_f64,
        1e-16_f64,
        1e-16_f64,
    ];
    let mut ngr_fwd: Vec<_> = NGR_POSITIVE_MTMS
        .iter()
        .map(|&v| {
            ScheduleNettingPosition::new(
                Money::new(v, Currency::USD).expect("mtm"),
                Money::new(100_000.0, Currency::USD).expect("notional"),
                ScheduleAssetClass::Equity,
                1.0,
            )
        })
        .collect();
    ngr_fwd.push(ScheduleNettingPosition::new(
        Money::new(-4_503_599_627_370_497.0, Currency::USD).expect("neg mtm"),
        Money::new(100_000.0, Currency::USD).expect("notional"),
        ScheduleAssetClass::Equity,
        1.0,
    ));
    let mut ngr_rev = ngr_fwd.clone();
    ngr_rev.reverse();
    let im_ngr_fwd = calc
        .calculate_netting_set_with_ngr(&ngr_fwd, as_of)
        .expect("ngr forward")
        .expect("some IM");
    let im_ngr_rev = calc
        .calculate_netting_set_with_ngr(&ngr_rev, as_of)
        .expect("ngr reverse")
        .expect("some IM");
    let expected_ngr = Money::from((94_500_i64, Currency::USD));
    assert_eq!(im_ngr_fwd.amount, expected_ngr);
    assert_eq!(im_ngr_fwd.amount, im_ngr_rev.amount);
    assert_eq!(im_ngr_fwd.breakdown, im_ngr_rev.breakdown);
}
