//! Factor model serialization tests for portfolio.

use finstack_quant_core::types::CurveId;
use finstack_quant_factor::risk::{
    ResidualAllocation, ResidualContributionSource, ResidualOverlay, ResidualSource,
    RiskDecomposition, apply_residual_contributions, decompose_factors,
};
use finstack_quant_factor::{CurveType, FactorId, MarketDependency, RiskMeasure};
use finstack_quant_portfolio::factor_model::{
    FactorAssignmentReport, FactorContributionDelta, PositionAssignment, StressPnl, StressResult,
    UnmatchedEntry, WhatIfResult,
};
use finstack_quant_portfolio::types::PositionId;

fn roundtrip_json<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string(value).expect("serialization should succeed");
    serde_json::from_str(&json).expect("deserialization should succeed")
}

fn assert_roundtrip_value<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let restored = roundtrip_json(value);
    assert_eq!(
        serde_json::to_value(value).expect("value serialization should succeed"),
        serde_json::to_value(&restored).expect("value reserialization should succeed")
    );
}

fn sample_decomposition() -> RiskDecomposition {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_factor::{
        FactorBasis, FactorCoordinate, FactorCovarianceMatrix, SensitivityMatrix,
    };
    let ids = vec![FactorId::new("Rates")];
    let cov = FactorCovarianceMatrix::new(ids.clone(), vec![0.000375]).unwrap();
    let matrix = SensitivityMatrix::from_rows(vec!["POS_1".into()], ids, vec![vec![400.]]).unwrap();
    let basis = FactorBasis {
        reporting_currency: Currency::USD,
        horizon_years: 1.,
        sensitivity_units: vec![FactorCoordinate::RatesBp],
        covariance_units: vec![FactorCoordinate::RatesBp],
    };
    let mut d = decompose_factors(&matrix, &cov, &RiskMeasure::Variance, &basis).unwrap();
    apply_residual_contributions(
        &mut d,
        ResidualOverlay {
            reporting_currency: Currency::USD,
            horizon_years: 1.,
            zero_cross_covariance: true,
            sources: vec![ResidualSource {
                source: ResidualContributionSource::Other,
                variance: 40.,
            }],
            allocations: vec![ResidualAllocation {
                position_id: "POS_1".into(),
                source: ResidualContributionSource::Other,
                residual_variance: 40.,
            }],
        },
    )
    .unwrap();
    d
}

#[test]
fn assignment_restoration_requires_one_row_per_position_and_matching_evidence() {
    let orphan = serde_json::json!({
        "assignments": [{"position_id": "POS_1", "mappings": [], "evidence": []}],
        "unmatched": [{"position_id": "POS_2", "dependency": {"spot": {"id": "AAPL"}}}]
    });
    let err = serde_json::from_value::<FactorAssignmentReport>(orphan).unwrap_err();
    assert!(
        err.to_string()
            .contains("unmatched dependency has no assignment row")
    );

    let row = serde_json::json!({
        "position_id": "POS_1",
        "mappings": [[{"spot": {"id":"AAPL"}}, "Tech", 1.0]],
        "evidence": [[{"spot": {"id":"AAPL"}}, {"cascade": [], "selection": {
            "mapping_table": {"rule": 0, "overlaps": []}
        }}]]
    });
    let double = serde_json::json!({"assignments":[row, row], "unmatched":[]});
    assert!(serde_json::from_value::<FactorAssignmentReport>(double).is_err());
    let conflict = serde_json::json!({"assignments":[row], "unmatched":[
        {"position_id":"POS_1","dependency":{"spot":{"id":"AAPL"}}}
    ]});
    assert!(serde_json::from_value::<FactorAssignmentReport>(conflict).is_err());
    let mut missing = row.clone();
    missing["evidence"] = serde_json::json!([]);
    assert!(serde_json::from_value::<PositionAssignment>(missing).is_err());
    let mut wrong = row;
    wrong["evidence"][0][0]["spot"]["id"] = serde_json::json!("MSFT");
    assert!(serde_json::from_value::<PositionAssignment>(wrong).is_err());
}

#[test]
fn restored_assignment_checks_selection_paths_and_credit_loadings() {
    use serde_json::json;

    let spot = json!({"spot":{"id":"AAPL"}});
    let descriptive = json!({
        "position_id":"P",
        "mappings":[[spot,"Equity",1.0]],
        "evidence":[[spot,{"cascade":[0],"selection":{"mapping_table":{"rule":1,"overlaps":[2,4]}}}]]
    });
    let table = serde_json::from_value::<PositionAssignment>(descriptive.clone()).unwrap();
    assert_eq!(table.mappings[0].2, 1.0);
    for overlaps in [json!([1]), json!([0, 2]), json!([2, 2]), json!([4, 2])] {
        let mut invalid = descriptive.clone();
        invalid["evidence"][0][1]["selection"]["mapping_table"]["overlaps"] = overlaps;
        assert!(serde_json::from_value::<PositionAssignment>(invalid).is_err());
    }
    let mut tree = descriptive.clone();
    tree["evidence"][0][1]["selection"] = json!({"hierarchical":{"path":[0,1]}});
    for row in [descriptive, tree.clone()] {
        let mut bad_beta = row.clone();
        bad_beta["mappings"][0][2] = json!(0.8);
        assert!(serde_json::from_value::<PositionAssignment>(bad_beta).is_err());
        let mut extra = row;
        extra["mappings"]
            .as_array_mut()
            .unwrap()
            .push(json!([spot, "Equity2", 1.0]));
        assert!(serde_json::from_value::<PositionAssignment>(extra).is_err());
    }
    tree["evidence"][0][1]["selection"]["hierarchical"]["path"] = json!(vec![0; 32]);
    assert!(serde_json::from_value::<PositionAssignment>(tree).is_err());

    let dep = json!({"credit_curve":{"id":"ACME-CDS"}});
    let credit = json!({
        "position_id":"P",
        "mappings":[
            [dep,"credit::generic",0.0],
            [dep,"credit::level0::Rating::IG",0.8],
            [dep,"credit::level1::Rating.Region::IG.EU",-0.5]
        ],
        "evidence":[[dep,{"cascade":[],"selection":{"credit":{
            "issuer_id":"ACME","proxy_source":null,"zero_levels":[2],"folded_levels":[3]
        }}}]]
    });
    let admitted = serde_json::from_value::<PositionAssignment>(credit.clone()).unwrap();
    assert_eq!(admitted.mappings[0].2, 0.0);
    assert_eq!(admitted.mappings[2].2, -0.5);
    for (pointer, value) in [
        ("/mappings/0/1", json!("not-generic")),
        ("/mappings/1/2", json!(0.0)),
        ("/mappings/1/1", json!("credit::level00::Rating::IG")),
        (
            "/mappings/2/1",
            json!("credit::level1::Rating.Region::HY.EU"),
        ),
        (
            "/mappings/2/1",
            json!("credit::level1::Rating.rating::IG.EU"),
        ),
        ("/evidence/0/1/selection/credit/issuer_id", json!(" ")),
        ("/evidence/0/1/selection/credit/proxy_source", json!(" ")),
        (
            "/evidence/0/1/selection/credit/proxy_source",
            json!("desk proxy"),
        ),
        ("/evidence/0/1/selection/credit/folded_levels", json!([2])),
        ("/evidence/0/1/selection/credit/folded_levels", json!([4])),
    ] {
        let mut invalid = credit.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(
            serde_json::from_value::<PositionAssignment>(invalid).is_err(),
            "{pointer}"
        );
    }
    let mut reversed = credit.clone();
    reversed["mappings"].as_array_mut().unwrap().swap(1, 2);
    assert!(serde_json::from_value::<PositionAssignment>(reversed).is_err());
    let mut wrong_kind = credit;
    wrong_kind["evidence"][0][0] = spot.clone();
    for mapping in wrong_kind["mappings"].as_array_mut().unwrap() {
        mapping[0] = spot.clone();
    }
    assert!(serde_json::from_value::<PositionAssignment>(wrong_kind).is_err());
}

#[test]
fn test_factor_model_report_types_roundtrip() {
    let dependency = MarketDependency::Curve {
        id: CurveId::new("USD-OIS"),
        curve_type: CurveType::Discount,
    };

    assert_roundtrip_value(&FactorAssignmentReport {
        assignments: vec![
            PositionAssignment {
                position_id: PositionId::new("POS_1"),
                evidence: vec![(
                    dependency.clone(),
                    finstack_quant_factor::MatchEvidence {
                        cascade: vec![],
                        selection: finstack_quant_factor::MatchSelection::MappingTable {
                            rule: 0,
                            overlaps: vec![],
                        },
                    },
                )],
                mappings: vec![(dependency, FactorId::new("Rates"), 1.0)],
            },
            PositionAssignment {
                position_id: PositionId::new("POS_2"),
                evidence: vec![],
                mappings: vec![],
            },
        ],
        unmatched: vec![UnmatchedEntry {
            position_id: PositionId::new("POS_2"),
            dependency: MarketDependency::Spot { id: "AAPL".into() },
        }],
    });

    assert_roundtrip_value(&FactorContributionDelta {
        factor_id: FactorId::new("Credit"),
        absolute_change: -12.5,
        relative_change: Some(-0.2),
    });

    let before = sample_decomposition();
    assert_eq!(before.total_risk, 100.);
    assert_roundtrip_value(&before);

    // The previous wire example claimed a nonzero change on two identical
    // snapshots. Such a delta cannot come from the position what-if engine.
    let stale = serde_json::json!({"before": before, "after":before,
        "delta":[{"factor_id":"Rates","absolute_change":5.0,"relative_change":0.1}]});
    assert!(serde_json::from_value::<WhatIfResult>(stale).is_err());
    let incomplete = serde_json::json!({"total_pnl":-1250.,"position_pnl":[["POS_1",-750.]]});
    assert!(serde_json::from_value::<StressPnl>(incomplete).is_err());
}

#[test]
fn scenario_wire_preserves_checked_risk_and_pnl_axes() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
    use finstack_quant_factor::{
        FactorCovarianceMatrix, FactorDefinition, FactorModelConfig, FactorType, MarketMapping,
        MatchingConfig, UnmatchedPolicy,
    };
    use finstack_quant_portfolio::{
        Portfolio,
        factor_model::FactorModel,
        position::{Position, PositionUnit},
        types::DUMMY_ENTITY_ID,
    };
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use std::sync::Arc;
    let date = time::macros::date!(2025 - 01 - 15);
    let market = MarketContext::new().insert_price("SPX", MarketScalar::unitless(100.).unwrap());
    let mut book = Portfolio::builder("equity")
        .base_currency(Currency::USD)
        .as_of(date);
    for (id, qty) in [("POS_1", 750.), ("POS_2", 500.)] {
        let equity = Equity::new(id, "SPX", Currency::USD, 1.0, "USD").with_spot_id("SPX");
        book = book.position(
            Position::new(
                id,
                DUMMY_ENTITY_ID,
                id,
                Arc::new(equity),
                qty,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    let book = book.build().unwrap();
    let factor = FactorDefinition {
        id: FactorId::new("SPX"),
        factor_type: FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot {
            tickers: vec!["SPX".into()],
        },
        description: None,
    };
    let model = FactorModel::from_config(FactorModelConfig {
        covariance: FactorCovarianceMatrix::new(vec![factor.id.clone()], vec![1.]).unwrap(),
        factors: vec![factor],
        matching: MatchingConfig::MappingTable(vec![]),
        horizon_years: 1.,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(crate::common::one_unit_bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .unwrap();
    let what_if = model.position_what_if(&book, &market, date, &[]).unwrap();
    assert_eq!(what_if.delta[0].absolute_change, 0.);
    assert_eq!(what_if.delta[0].relative_change, Some(0.));
    assert_roundtrip_value(&what_if);
    let mut missing = serde_json::to_value(&what_if).unwrap();
    missing["delta"] = serde_json::json!([]);
    assert!(serde_json::from_value::<WhatIfResult>(missing).is_err());
    let mut inconsistent = serde_json::to_value(&what_if).unwrap();
    inconsistent["after"]["basis"]["reporting_currency"] = serde_json::json!("EUR");
    assert!(serde_json::from_value::<WhatIfResult>(inconsistent).is_err());

    // The 1% fall from USD 100 loses exactly one dollar per share.
    let stress = model
        .factor_stress(&book, &market, date, &[(FactorId::new("SPX"), -1.)])
        .unwrap();
    assert_eq!(stress.pnl.total_pnl, -1250.);
    assert_eq!(
        stress.pnl.position_pnl,
        vec![
            (PositionId::new("POS_1"), -750.),
            (PositionId::new("POS_2"), -500.)
        ]
    );
    assert_roundtrip_value(&stress.pnl);
    assert_roundtrip_value(&stress);
    for id in ["POS_2", "UNKNOWN"] {
        let mut wrong = serde_json::to_value(&stress).unwrap();
        wrong["position_pnl"][0][0] = serde_json::json!(id);
        assert!(serde_json::from_value::<StressResult>(wrong).is_err());
    }
}
