//! Table contracts for credit models and their results.
//!
//! Each export is built from the real model or engine output and checked for
//! column order, column types, row count and values derived from the input.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_models::credit::entity_recovery::{
    ClaimObligor, EntityClaim, RecoveryEntity, RecoveryStructure, entity_recovery,
};
use finstack_quant_models::credit::lgd::{
    BetaRecovery, CollateralPiece, WorkoutCollateralType, WorkoutCosts, WorkoutLgd,
};
use finstack_quant_models::credit::liability_management::{
    ExchangeOffer, ExchangeType, LmeTerms, analyze_exchange_offer, analyze_lme,
};
use finstack_quant_models::credit::migration::{GeneratorMatrix, RatingScale, TransitionMatrix};
use finstack_quant_models::credit::pd::{MasterScale, MasterScaleGrade, MasterScaleResult};
use finstack_quant_models::credit::scoring::{AltmanZScoreInput, ScoringZone, altman_z_score};
use finstack_quant_models::credit::{DynamicRecoverySpec, EndogenousHazardSpec, MertonModel};

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn data<'a>(table: &'a TableEnvelope, name: &str) -> &'a TableColumnData {
    &table
        .column(name)
        .unwrap_or_else(|| panic!("missing column {name}"))
        .data
}

fn nstr(values: &[&str]) -> TableColumnData {
    TableColumnData::NullableString(values.iter().map(|v| Some((*v).to_owned())).collect())
}

fn nf64(values: &[f64]) -> TableColumnData {
    TableColumnData::NullableFloat64(values.iter().copied().map(Some).collect())
}

fn f64s(values: &[f64]) -> TableColumnData {
    TableColumnData::Float64(values.to_vec())
}

fn float_cell(table: &TableEnvelope, name: &str) -> f64 {
    match data(table, name) {
        TableColumnData::Float64(values) => values[0],
        TableColumnData::NullableFloat64(values) => values[0].expect("non-null cell"),
        other => panic!("column {name} is not numeric: {other:?}"),
    }
}

fn three_grade_scale() -> MasterScale {
    MasterScale::new(
        finstack_quant_models::credit::CalibrationSnapshot {
            id: "test".into(),
            source: "Illustrative inputs".into(),
            version: "1".into(),
            effective_date: time::macros::date!(2026 - 11 - 11),
            applicability: "Synthetic corporate credits".into(),
        },
        "corporate_1y_default_ttc".into(),
        vec![
            MasterScaleGrade {
                label: "A".into(),
                upper_pd: 0.01,
                central_pd: 0.005,
            },
            MasterScaleGrade {
                label: "B".into(),
                upper_pd: 0.10,
                central_pd: 0.04,
            },
            MasterScaleGrade {
                label: "C".into(),
                upper_pd: 1.0,
                central_pd: 0.30,
            },
        ],
    )
    .expect("valid scale")
}

#[test]
fn master_scale_tables_export_grades_and_mapped_pds() {
    let scale = three_grade_scale();
    let table = scale.to_table().expect("scale table");
    assert_eq!(names(&table), ["label", "upper_pd", "central_pd"]);
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(*data(&table, "label"), nstr(&["A", "B", "C"]));
    assert_eq!(*data(&table, "upper_pd"), nf64(&[0.01, 0.10, 1.0]));
    assert_eq!(*data(&table, "central_pd"), nf64(&[0.005, 0.04, 0.30]));

    let mapped = scale
        .map_pds(&[0.5, 0.001, 0.05], "corporate_1y_default_ttc")
        .expect("valid pds");
    let rows = MasterScaleResult::table_from_rows(&mapped).expect("rows table");
    assert_eq!(
        names(&rows),
        [
            "grade",
            "grade_index",
            "input_pd",
            "central_pd",
            "scale_id",
            "scale_version",
            "probability_basis"
        ]
    );
    assert_eq!(*data(&rows, "grade"), nstr(&["C", "A", "B"]));
    assert_eq!(
        *data(&rows, "grade_index"),
        TableColumnData::NullableInt64(vec![Some(2), Some(0), Some(1)])
    );
    assert_eq!(*data(&rows, "input_pd"), nf64(&[0.5, 0.001, 0.05]));
    assert_eq!(*data(&rows, "central_pd"), nf64(&[0.30, 0.005, 0.04]));

    let single = mapped[2].to_table().expect("single row");
    assert_eq!(single.get_row_count(), 1);
    assert_eq!(*data(&single, "grade"), nstr(&["B"]));
}

#[test]
fn workout_lgd_tables_export_collateral_and_evaluated_loss() {
    let workout = WorkoutLgd::builder()
        .collateral(
            CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 75.0, 0.30).expect("piece"),
        )
        .workout_years(2.0)
        .discount_rate(0.06)
        .costs(WorkoutCosts::new(0.04, 0.03).expect("costs"))
        .build()
        .expect("workout");
    let table = workout.to_table().expect("collateral table");
    assert_eq!(
        names(&table),
        ["id", "collateral_type", "book_value", "haircut"]
    );
    assert_eq!(*data(&table, "collateral_type"), nstr(&["real_estate"]));
    assert_eq!(*data(&table, "book_value"), nf64(&[75.0]));
    assert_eq!(*data(&table, "haircut"), nf64(&[0.30]));

    let result = workout.evaluate(90.0).expect("evaluate");
    let table = result.to_table().expect("result table");
    assert_eq!(
        names(&table),
        ["signed_proceeds", "net_recovery", "lgd", "recovery_rate"]
    );
    // USD 46.20 net collateral at year two, discounted at 6% annually.
    assert!((float_cell(&table, "net_recovery") - 41.117_835_528_657_885).abs() < 1e-12);
    assert!((float_cell(&table, "lgd") - 0.543_135_160_792_690_2).abs() < 1e-12);
    assert!((float_cell(&table, "recovery_rate") - 0.456_864_839_207_309_8).abs() < 1e-12);
}

#[test]
fn recovery_and_hazard_specs_export_reference_points_and_models() {
    let recovery = DynamicRecoverySpec::inverse_power(0.4, 100.0, 0.5).expect("spec");
    let table = recovery.to_table().expect("recovery table");
    assert_eq!(names(&table), ["base_recovery", "base_notional", "model"]);
    assert_eq!(*data(&table, "base_recovery"), nf64(&[0.4]));
    assert_eq!(*data(&table, "base_notional"), nf64(&[100.0]));
    assert_eq!(
        *data(&table, "model"),
        nstr(&[r#"{"inverse_power":{"exponent":0.5}}"#])
    );

    let hazard = EndogenousHazardSpec::power_law(0.02, 3.0, 2.0).expect("spec");
    let table = hazard.to_table().expect("hazard table");
    assert_eq!(
        names(&table),
        ["base_hazard_rate", "base_leverage", "leverage_hazard_map"]
    );
    assert_eq!(*data(&table, "base_hazard_rate"), nf64(&[0.02]));
    assert_eq!(*data(&table, "base_leverage"), nf64(&[3.0]));
    assert_eq!(
        *data(&table, "leverage_hazard_map"),
        nstr(&[r#"{"power_law":{"exponent":2.0}}"#])
    );
}

#[test]
fn entity_recovery_table_exports_claims_in_input_order() {
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let claim = |id: &str, amount, rank| EntityClaim {
        id: id.into(),
        amount: usd(amount),
        liens: vec![],
        obligors: vec![ClaimObligor {
            entity: "borrower".into(),
            rank,
            cap: None,
        }],
    };
    let result = entity_recovery(&RecoveryStructure {
        entities: vec![RecoveryEntity {
            id: "borrower".into(),
            assets: usd(120),
            administrative_cost: None,
            owner: None,
        }],
        pools: vec![],
        claims: vec![claim("junior", 50, 2), claim("senior", 100, 1)],
        intercompany: vec![],
    })
    .expect("recoveries");
    let table = result.to_table().expect("recovery table");
    assert_eq!(
        names(&table),
        [
            "id",
            "currency",
            "amount",
            "recovered",
            "shortfall",
            "recovery_rate"
        ]
    );
    // The senior claim is paid in full, which leaves 20 of 50 for the junior.
    assert_eq!(*data(&table, "id"), nstr(&["junior", "senior"]));
    assert_eq!(*data(&table, "currency"), nstr(&["USD", "USD"]));
    assert_eq!(*data(&table, "amount"), nf64(&[50.0, 100.0]));
    assert_eq!(*data(&table, "recovered"), nf64(&[20.0, 100.0]));
    assert_eq!(*data(&table, "shortfall"), nf64(&[30.0, 0.0]));
    assert_eq!(*data(&table, "recovery_rate"), nf64(&[0.4, 1.0]));
}

#[test]
fn merton_tables_export_parameters_and_long_format_paths() {
    let model = MertonModel::new(
        100.0,
        0.25,
        80.0,
        0.03,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("model");
    let table = model.to_table().expect("model table");
    assert_eq!(
        names(&table),
        [
            "asset_value",
            "asset_vol",
            "debt_barrier",
            "risk_free_rate",
            "payout_rate",
            "barrier_type",
            "dynamics",
        ]
    );
    assert_eq!(*data(&table, "asset_value"), nf64(&[100.0]));
    assert_eq!(*data(&table, "debt_barrier"), nf64(&[80.0]));
    assert_eq!(*data(&table, "payout_rate"), nf64(&[0.0]));
    assert_eq!(*data(&table, "barrier_type"), nstr(&["terminal"]));
    assert_eq!(*data(&table, "dynamics"), nstr(&["geometric_brownian"]));

    let paths = model
        .simulate_paths(2, 3, 1.0, 7, 0, false)
        .expect("simulated paths");
    let table = paths.to_table().expect("paths table");
    assert_eq!(names(&table), ["path", "time", "asset_value"]);
    assert_eq!(table.get_row_count(), 8);
    assert_eq!(
        *data(&table, "path"),
        TableColumnData::Int64(vec![0, 0, 0, 0, 1, 1, 1, 1])
    );
    let mut times = paths.times.clone();
    times.extend_from_slice(&paths.times);
    assert_eq!(*data(&table, "time"), TableColumnData::Float64(times));
    assert_eq!(paths.times.first(), Some(&0.0));
    assert!((paths.times[3] - 1.0).abs() < 1e-12);
    let TableColumnData::Float64(values) = data(&table, "asset_value") else {
        panic!("asset_value column type");
    };
    assert_eq!(values, &paths.asset_values);
    assert_eq!(values[0], 100.0);
    assert_eq!(values[4], 100.0);
}

#[test]
fn liability_management_tables_export_offer_and_exercise_economics() {
    let usd = |amount: i64| {
        finstack_quant_core::money::Money::from((
            amount,
            finstack_quant_core::currency::Currency::USD,
        ))
    };
    let offer = analyze_exchange_offer(&ExchangeOffer {
        position_id: "holder-a".into(),
        valuation_date: time::macros::date!(2026 - 03 - 31),
        exchange_type: ExchangeType::Discount,
        holdout_pv: usd(45),
        replacement_claims_pv: usd(80),
        tender_cash_pv: usd(2),
        equity_pv: usd(0),
        minimum_gain: usd(1),
        old_par: None,
    })
    .expect("offer");
    let table = offer.to_table().expect("offer table");
    assert_eq!(
        names(&table),
        [
            "position_id",
            "valuation_date",
            "exchange_type",
            "currency",
            "holdout_pv",
            "replacement_claims_pv",
            "tender_cash_pv",
            "equity_pv",
            "minimum_gain",
            "old_par",
            "tender_pv",
            "pv_gain",
            "breakeven_holdout_pv",
            "tender_pv_per_old_par",
            "clears_hurdle",
        ]
    );
    for (name, expected) in [
        ("currency", "USD"),
        ("exchange_type", "discount"),
        ("tender_pv", "82"),
        ("pv_gain", "37"),
    ] {
        assert_eq!(
            *data(&table, name),
            TableColumnData::String(vec![expected.into()])
        );
    }
    assert_eq!(
        *data(&table, "clears_hurdle"),
        TableColumnData::Boolean(vec![true])
    );

    let lme = analyze_lme(&LmeTerms::TenderOffer {
        notional: usd(100),
        purchase_price_fraction: rust_decimal::Decimal::new(9, 1),
        participation_fraction: rust_decimal::Decimal::ONE,
        gross_debt: Some(usd(100)),
        ebitda: Some(usd(10)),
    })
    .expect("lme");
    let table = lme.to_table().expect("lme table");
    assert_eq!(
        names(&table),
        [
            "lme_type",
            "currency",
            "cost",
            "participating_par",
            "remaining_target_par",
            "notional_reduction",
            "discount_capture",
            "discount_capture_fraction",
            "transfer_fraction",
            "pre_total_debt",
            "post_total_debt",
            "pre_leverage",
            "post_leverage",
            "leverage_reduction",
        ]
    );
    assert_eq!(
        *data(&table, "lme_type"),
        TableColumnData::String(vec!["tender_offer".into()])
    );
    for (column, value) in [
        ("cost", "90"),
        ("participating_par", "100"),
        ("remaining_target_par", "0"),
        ("notional_reduction", "100"),
        ("discount_capture", "10"),
        ("discount_capture_fraction", "0.1"),
    ] {
        assert_eq!(
            *data(&table, column),
            TableColumnData::NullableString(vec![Some(value.into())])
        );
    }
    let impact = lme.leverage_impact.as_ref().expect("leverage impact");
    assert_eq!(
        *data(&table, "pre_leverage"),
        TableColumnData::NullableFloat64(vec![Some(10.0)])
    );
    assert_eq!(
        *data(&table, "post_total_debt"),
        TableColumnData::NullableString(vec![Some("0".into())])
    );

    let leverage = impact.to_table().expect("leverage table");
    assert_eq!(
        names(&leverage),
        [
            "currency",
            "pre_total_debt",
            "post_total_debt",
            "pre_leverage",
            "post_leverage",
            "leverage_reduction",
        ]
    );
    assert_eq!(
        *data(&leverage, "pre_total_debt"),
        TableColumnData::String(vec!["100".into()])
    );
    assert_eq!(*data(&leverage, "pre_leverage"), f64s(&[10.0]));
    assert_eq!(*data(&leverage, "leverage_reduction"), f64s(&[10.0]));

    let dropdown = analyze_lme(&LmeTerms::Dropdown {
        asset_basis: "IP portfolio".into(),
        currency: finstack_quant_core::currency::Currency::USD,
        transfer_fraction: rust_decimal::Decimal::new(35, 2),
    })
    .expect("dropdown")
    .to_table()
    .expect("dropdown table");
    assert_eq!(
        *data(&dropdown, "discount_capture_fraction"),
        TableColumnData::NullableString(vec![None])
    );
    assert_eq!(
        *data(&dropdown, "transfer_fraction"),
        TableColumnData::NullableString(vec![Some("0.35".into())])
    );

    let unlevered = analyze_lme(&LmeTerms::TenderOffer {
        notional: usd(100),
        purchase_price_fraction: rust_decimal::Decimal::new(9, 1),
        participation_fraction: rust_decimal::Decimal::ONE,
        gross_debt: None,
        ebitda: None,
    })
    .expect("lme without ebitda");
    let table = unlevered.to_table().expect("lme table");
    for column in ["pre_total_debt", "post_total_debt"] {
        assert_eq!(
            *data(&table, column),
            TableColumnData::NullableString(vec![None])
        );
    }
    for column in ["pre_leverage", "post_leverage", "leverage_reduction"] {
        assert_eq!(
            *data(&table, column),
            TableColumnData::NullableFloat64(vec![None]),
            "{column}"
        );
    }
}

#[test]
fn scoring_and_beta_recovery_tables_export_single_rows() {
    let score = altman_z_score(&AltmanZScoreInput {
        working_capital_to_total_assets: 0.1,
        retained_earnings_to_total_assets: 0.2,
        ebit_to_total_assets: 0.1,
        market_equity_to_total_liabilities: 1.0,
        sales_to_total_assets: 1.0,
    })
    .expect("score");
    // 1.2*0.1 + 1.4*0.2 + 3.3*0.1 + 0.6*1.0 + 0.999*1.0 = 2.329: the grey zone.
    assert!((score.score - 2.329).abs() < 1e-12);
    assert_eq!(score.zone, Some(ScoringZone::Grey));
    let table = score.to_table().expect("score table");
    assert_eq!(
        names(&table),
        ["model", "score", "zone", "model_probability"]
    );
    assert_eq!(
        *data(&table, "model"),
        TableColumnData::String(vec!["altman_z_score".to_owned()])
    );
    assert_eq!(*data(&table, "score"), f64s(&[score.score]));
    assert_eq!(
        *data(&table, "zone"),
        TableColumnData::NullableString(vec![Some("grey".into())])
    );
    assert_eq!(
        *data(&table, "model_probability"),
        TableColumnData::NullableFloat64(vec![None])
    );

    let beta = BetaRecovery::new(0.4, 0.2).expect("beta");
    let table = beta.to_table().expect("beta table");
    assert_eq!(names(&table), ["mean", "std_dev", "alpha", "beta_param"]);
    assert_eq!(*data(&table, "mean"), f64s(&[0.4]));
    assert_eq!(*data(&table, "std_dev"), f64s(&[0.2]));
    // Method of moments: alpha + beta = m(1-m)/s^2 - 1 = 5, split by the mean.
    assert!((float_cell(&table, "alpha") - 2.0).abs() < 1e-12);
    assert!((float_cell(&table, "beta_param") - 3.0).abs() < 1e-12);
}

fn three_state_scale() -> RatingScale {
    RatingScale::custom(vec!["A".into(), "B".into(), "D".into()], Some("D")).expect("valid scale")
}

#[test]
fn migration_tables_are_labelled_square_matrices() {
    let data_rows = [0.9, 0.08, 0.02, 0.1, 0.8, 0.1, 0.0, 0.0, 1.0];
    let matrix = TransitionMatrix::new(three_state_scale(), &data_rows, 1.0).expect("matrix");
    let table = matrix.to_table().expect("transition table");
    assert_eq!(names(&table), ["from_state", "A", "B", "D"]);
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(
        *data(&table, "from_state"),
        TableColumnData::String(vec!["A".into(), "B".into(), "D".into()])
    );
    // Destination columns read down the matrix: column "D" holds each origin's PD.
    assert_eq!(*data(&table, "A"), f64s(&[0.9, 0.1, 0.0]));
    assert_eq!(*data(&table, "B"), f64s(&[0.08, 0.8, 0.0]));
    assert_eq!(*data(&table, "D"), f64s(&[0.02, 0.1, 1.0]));

    let generator = GeneratorMatrix::new(
        three_state_scale(),
        &[-0.1, 0.08, 0.02, 0.1, -0.2, 0.1, 0.0, 0.0, 0.0],
    )
    .expect("generator");
    let table = generator.to_table().expect("generator table");
    assert_eq!(names(&table), ["from_state", "A", "B", "D"]);
    assert_eq!(*data(&table, "A"), f64s(&[-0.1, 0.1, 0.0]));
    assert_eq!(*data(&table, "B"), f64s(&[0.08, -0.2, 0.0]));
    assert_eq!(*data(&table, "D"), f64s(&[0.02, 0.1, 0.0]));
}
