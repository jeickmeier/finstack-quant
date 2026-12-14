//! Table contracts for credit models and their results.
//!
//! Each export is built from the real model or engine output and checked for
//! column order, column types, row count and values derived from the input.

use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_models::credit::lgd::{
    BetaRecovery, CollateralPiece, WorkoutCollateralType, WorkoutCosts, WorkoutLgd,
};
use finstack_quant_models::credit::liability_management::{
    ExchangeOffer, ExchangeType, LmeTerms, analyze_exchange_offer, analyze_lme,
};
use finstack_quant_models::credit::migration::{GeneratorMatrix, RatingScale, TransitionMatrix};
use finstack_quant_models::credit::pd::{MasterScale, MasterScaleGrade, MasterScaleResult};
use finstack_quant_models::credit::recovery_waterfall::{RecoveryClaim, allocate_recovery};
use finstack_quant_models::credit::scoring::{AltmanZScoreInput, ScoringZone, altman_z_score};
use finstack_quant_models::credit::{DynamicRecoverySpec, EndogenousHazardSpec, MertonModel};

fn names(table: &TableEnvelope) -> Vec<&str> {
    table.columns.iter().map(|c| c.name.as_str()).collect()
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
    MasterScale::new(vec![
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
    ])
    .expect("valid scale")
}

#[test]
fn master_scale_tables_export_grades_and_mapped_pds() {
    let scale = three_grade_scale();
    let table = scale.to_table().expect("scale table");
    assert_eq!(names(&table), ["label", "upper_pd", "central_pd"]);
    assert_eq!(table.row_count, 3);
    assert_eq!(*data(&table, "label"), nstr(&["A", "B", "C"]));
    assert_eq!(*data(&table, "upper_pd"), nf64(&[0.01, 0.10, 1.0]));
    assert_eq!(*data(&table, "central_pd"), nf64(&[0.005, 0.04, 0.30]));

    let mapped = scale.map_pds(&[0.5, 0.001, 0.05]).expect("valid pds");
    let rows = MasterScaleResult::table_from_rows(&mapped).expect("rows table");
    assert_eq!(
        names(&rows),
        ["grade", "grade_index", "input_pd", "central_pd"]
    );
    assert_eq!(*data(&rows, "grade"), nstr(&["C", "A", "B"]));
    assert_eq!(
        *data(&rows, "grade_index"),
        TableColumnData::NullableInt64(vec![Some(2), Some(0), Some(1)])
    );
    assert_eq!(*data(&rows, "input_pd"), nf64(&[0.5, 0.001, 0.05]));
    assert_eq!(*data(&rows, "central_pd"), nf64(&[0.30, 0.005, 0.04]));

    let single = mapped[2].to_table().expect("single row");
    assert_eq!(single.row_count, 1);
    assert_eq!(*data(&single, "grade"), nstr(&["B"]));
}

#[test]
fn workout_lgd_tables_export_collateral_and_evaluated_loss() {
    let workout = WorkoutLgd::builder()
        .collateral(
            CollateralPiece::new(WorkoutCollateralType::RealEstate, 75.0, 0.30).expect("piece"),
        )
        .workout_years(2.0)
        .discount_rate(0.06)
        .costs(WorkoutCosts::new(0.04, 0.03).expect("costs"))
        .build()
        .expect("workout");
    let table = workout.to_table().expect("collateral table");
    assert_eq!(names(&table), ["collateral_type", "book_value", "haircut"]);
    assert_eq!(*data(&table, "collateral_type"), nstr(&["real_estate"]));
    assert_eq!(*data(&table, "book_value"), nf64(&[75.0]));
    assert_eq!(*data(&table, "haircut"), nf64(&[0.30]));

    let result = workout.evaluate(90.0).expect("evaluate");
    let table = result.to_table().expect("result table");
    assert_eq!(names(&table), ["net_recovery", "lgd", "recovery_rate"]);
    assert_eq!(*data(&table, "net_recovery"), f64s(&[result.net_recovery]));
    let lgd = float_cell(&table, "lgd");
    let recovery_rate = float_cell(&table, "recovery_rate");
    assert!(lgd > 0.0 && lgd < 1.0);
    assert!((lgd + recovery_rate - 1.0).abs() < 1e-12);
    assert!((recovery_rate - result.net_recovery / 90.0).abs() < 1e-12);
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

fn claim(id: &str, priority: u32, principal: f64, collateral: Option<f64>) -> RecoveryClaim {
    RecoveryClaim {
        id: id.to_string(),
        seniority: format!("priority_{priority}"),
        priority,
        principal,
        accrued: 0.0,
        penalties: 0.0,
        collateral_value: collateral,
        collateral_haircut: 0.25,
    }
}

#[test]
fn recovery_waterfall_tables_export_allocations_in_priority_order() {
    let claims = vec![
        claim("junior", 2, 50.0, None),
        claim("secured", 1, 100.0, Some(60.0)),
    ];
    let result = allocate_recovery(120.0, &claims).expect("waterfall");
    let table = result.to_table().expect("waterfall table");
    assert_eq!(
        names(&table),
        [
            "id",
            "seniority",
            "priority",
            "total_claim",
            "collateral_recovery",
            "general_recovery",
            "total_recovery",
            "recovery_rate",
            "deficiency",
        ]
    );
    assert_eq!(table.row_count, 2);
    assert_eq!(*data(&table, "id"), nstr(&["secured", "junior"]));
    assert_eq!(
        *data(&table, "seniority"),
        nstr(&["priority_1", "priority_2"])
    );
    assert_eq!(
        *data(&table, "priority"),
        TableColumnData::NullableInt64(vec![Some(1), Some(2)])
    );
    assert_eq!(*data(&table, "total_claim"), nf64(&[100.0, 50.0]));
    // Net collateral is 60 * (1 - 0.25) = 45 and the secured claim is then
    // made whole from the general estate before the junior claim recovers 20.
    assert_eq!(*data(&table, "collateral_recovery"), nf64(&[45.0, 0.0]));
    assert_eq!(*data(&table, "total_recovery"), nf64(&[100.0, 20.0]));
    assert_eq!(*data(&table, "recovery_rate"), nf64(&[1.0, 0.4]));
    assert_eq!(*data(&table, "deficiency"), nf64(&[0.0, 30.0]));

    let single = result.allocations[1].to_table().expect("allocation table");
    assert_eq!(single.row_count, 1);
    assert_eq!(names(&single), names(&table));
    assert_eq!(*data(&single, "id"), nstr(&["junior"]));
}

#[test]
fn merton_tables_export_parameters_and_long_format_paths() {
    let model = MertonModel::new(100.0, 0.25, 80.0, 0.03, None, None, None).expect("model");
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
        .simulate_paths(2, 3, 1.0, 7, false)
        .expect("simulated paths");
    let table = paths.to_table().expect("paths table");
    assert_eq!(names(&table), ["path", "time", "asset_value"]);
    assert_eq!(table.row_count, 8);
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
        notional: 100.0,
        purchase_price_fraction: 0.9,
        participation_fraction: 1.0,
        ebitda: Some(10.0),
    })
    .expect("lme");
    let table = lme.to_table().expect("lme table");
    assert_eq!(
        names(&table),
        [
            "lme_type",
            "cost",
            "notional_reduction",
            "discount_capture",
            "discount_capture_fraction",
            "remaining_holder_impact_fraction",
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
    assert!((float_cell(&table, "cost") - 90.0).abs() < 1e-12);
    assert!((float_cell(&table, "notional_reduction") - 100.0).abs() < 1e-12);
    assert!((float_cell(&table, "discount_capture") - 10.0).abs() < 1e-12);
    assert_eq!(
        *data(&table, "discount_capture_fraction"),
        TableColumnData::NullableFloat64(vec![lme.discount_capture_fraction])
    );
    let impact = lme.leverage_impact.as_ref().expect("leverage impact");
    assert_eq!(
        *data(&table, "pre_leverage"),
        TableColumnData::NullableFloat64(vec![Some(impact.pre_leverage)])
    );
    assert_eq!(
        *data(&table, "post_total_debt"),
        TableColumnData::NullableFloat64(vec![Some(impact.post_total_debt)])
    );

    let leverage = impact.to_table().expect("leverage table");
    assert_eq!(
        names(&leverage),
        [
            "pre_total_debt",
            "post_total_debt",
            "pre_leverage",
            "post_leverage",
            "leverage_reduction",
        ]
    );
    assert_eq!(*data(&leverage, "pre_total_debt"), f64s(&[100.0]));
    assert_eq!(*data(&leverage, "pre_leverage"), f64s(&[10.0]));
    assert_eq!(
        *data(&leverage, "leverage_reduction"),
        f64s(&[impact.pre_leverage - impact.post_leverage])
    );

    let dropdown = analyze_lme(&LmeTerms::Dropdown {
        asset_basis: "IP portfolio".into(),
        transfer_fraction: 0.35,
    })
    .expect("dropdown")
    .to_table()
    .expect("dropdown table");
    assert_eq!(
        *data(&dropdown, "discount_capture_fraction"),
        TableColumnData::NullableFloat64(vec![None])
    );
    assert_eq!(
        *data(&dropdown, "remaining_holder_impact_fraction"),
        f64s(&[0.35])
    );

    let unlevered = analyze_lme(&LmeTerms::TenderOffer {
        notional: 100.0,
        purchase_price_fraction: 0.9,
        participation_fraction: 1.0,
        ebitda: None,
    })
    .expect("lme without ebitda");
    let table = unlevered.to_table().expect("lme table");
    for column in [
        "pre_total_debt",
        "post_total_debt",
        "pre_leverage",
        "post_leverage",
        "leverage_reduction",
    ] {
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
    // 1.2*0.1 + 1.4*0.2 + 3.3*0.1 + 0.6*1.0 + 1.0*1.0 = 2.33: the grey zone.
    assert!((score.score - 2.33).abs() < 1e-12);
    assert_eq!(score.zone, ScoringZone::Grey);
    let table = score.to_table().expect("score table");
    assert_eq!(names(&table), ["model", "score", "zone", "implied_pd"]);
    assert_eq!(
        *data(&table, "model"),
        TableColumnData::String(vec![score.model.clone()])
    );
    assert_eq!(*data(&table, "score"), f64s(&[score.score]));
    assert_eq!(
        *data(&table, "zone"),
        TableColumnData::String(vec!["grey".into()])
    );
    assert_eq!(
        *data(&table, "implied_pd"),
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
    RatingScale::custom(vec!["A".into(), "B".into(), "D".into()], None).expect("valid scale")
}

#[test]
fn migration_tables_are_labelled_square_matrices() {
    let data_rows = [0.9, 0.08, 0.02, 0.1, 0.8, 0.1, 0.0, 0.0, 1.0];
    let matrix = TransitionMatrix::new(three_state_scale(), &data_rows, 1.0).expect("matrix");
    let table = matrix.to_table().expect("transition table");
    assert_eq!(names(&table), ["from_state", "A", "B", "D"]);
    assert_eq!(table.row_count, 3);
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
