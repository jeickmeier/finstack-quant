//! Table contracts for margin agreements, calls, calculators and regulatory results.
//!
//! Each export is produced from a real engine result where one exists and is
//! checked for column order, column types, row count and the values derived
//! from the input.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_margin::calculators::VmCalculator;
use finstack_quant_margin::calculators::im::{
    ScheduleAssetClass, ScheduleImCalculator, ScheduleNettingPosition,
};
use finstack_quant_margin::metrics::{
    ExcessCollateral, Haircut01, MarginFundingCost, MarginUtilization,
};
use finstack_quant_margin::regulatory::frtb::{FrtbSbaEngine, FrtbSensitivities};
use finstack_quant_margin::regulatory::sa_ccr::{
    SaCcrAssetClass, SaCcrEngine, SaCcrNettingSetConfig, SaCcrOptionType, SaCcrSupervisoryCategory,
    SaCcrTrade,
};
use finstack_quant_margin::table::ExposureRow;
use finstack_quant_margin::types::{
    CollateralAssetClass, CollateralEligibility, ConcentrationBreach, CsaSpec,
    EligibleCollateralSchedule, MarginCall, MaturityConstraints, NettingSetId,
};
use finstack_quant_margin::xva::mva::{
    ImProfile, ImProjectionBasis, MarginFundingSpread, compute_mva,
};
use finstack_quant_margin::xva::types::{
    ExposureBasis, ExposureDiagnostics, ExposureProfile, XvaResult,
};
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite fixture")
}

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

fn strs(values: &[&str]) -> TableColumnData {
    TableColumnData::String(values.iter().map(|v| (*v).to_owned()).collect())
}

fn dates_col(values: &[Date]) -> TableColumnData {
    TableColumnData::Date(values.to_vec())
}

fn date_of(year: i32, month: time::Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("date")
}

#[test]
fn margin_call_table_exports_engine_calls_in_order() {
    let calc = VmCalculator::new(CsaSpec::usd_regulatory("USD-OIS").expect("registry"));
    let calls = calc
        .generate_margin_calls(
            &[
                (date!(2024 - 06 - 19), usd(1_000_000.0)),
                (date!(2024 - 06 - 22), usd(3_000_000.0)),
            ],
            usd(0.0),
        )
        .expect("calls");
    assert_eq!(calls.len(), 2);

    let table = MarginCall::to_table(&calls).expect("table");
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        names(&table),
        [
            "call_date",
            "settlement_date",
            "call_type",
            "amount",
            "mtm_trigger",
            "threshold",
            "mta_applied",
            "currency",
        ]
    );
    assert_eq!(
        *data(&table, "call_date"),
        dates_col(&[date!(2024 - 06 - 20), date!(2024 - 06 - 24)])
    );
    assert_eq!(
        *data(&table, "settlement_date"),
        dates_col(&[date!(2024 - 06 - 21), date!(2024 - 06 - 25)])
    );
    let types: Vec<String> = calls.iter().map(|c| c.call_type.to_string()).collect();
    assert_eq!(*data(&table, "call_type"), TableColumnData::String(types));
    assert_eq!(
        *data(&table, "amount"),
        f64s(&calls.iter().map(|c| c.amount.amount()).collect::<Vec<_>>())
    );
    assert_eq!(
        *data(&table, "mtm_trigger"),
        f64s(&[1_000_000.0, 3_000_000.0])
    );
    assert_eq!(
        *data(&table, "mta_applied"),
        f64s(
            &calls
                .iter()
                .map(|c| c.mta_applied.amount())
                .collect::<Vec<_>>()
        )
    );
    assert_eq!(*data(&table, "currency"), strs(&["USD", "USD"]));

    let empty = MarginCall::to_table(&[]).expect("empty");
    assert_eq!(empty.get_row_count(), 0);
    assert_eq!(names(&empty), names(&table));
}

#[test]
fn vm_result_table_reports_engine_call_as_one_typed_row() {
    let calc = VmCalculator::new(CsaSpec::usd_regulatory("USD-OIS").expect("registry"));
    let result = calc
        .calculate(usd(1_000_000.0), usd(0.0), date!(2024 - 06 - 19))
        .expect("vm");
    let table = result.to_table().expect("table");

    assert_eq!(table.get_row_count(), 1);
    assert_eq!(
        names(&table),
        [
            "date",
            "settlement_date",
            "gross_exposure",
            "threshold",
            "independent_amount",
            "net_exposure",
            "collateral_balance",
            "unrounded_call",
            "mta",
            "rounding_increment",
            "post_amount",
            "collect_amount",
            "net_margin",
            "requires_call",
            "currency",
        ]
    );
    assert_eq!(*data(&table, "date"), dates_col(&[date!(2024 - 06 - 20)]));
    assert_eq!(
        *data(&table, "settlement_date"),
        dates_col(&[date!(2024 - 06 - 21)])
    );
    assert_eq!(*data(&table, "gross_exposure"), f64s(&[1_000_000.0]));
    assert_eq!(*data(&table, "collateral_balance"), f64s(&[0.0]));
    assert_eq!(
        *data(&table, "collect_amount"),
        f64s(&[result.collect_amount.amount()])
    );
    assert_eq!(
        *data(&table, "net_margin"),
        f64s(&[result.net_margin().amount()])
    );
    assert_eq!(
        *data(&table, "requires_call"),
        TableColumnData::Boolean(vec![true])
    );
    assert_eq!(*data(&table, "currency"), strs(&["USD"]));
}

#[test]
fn im_result_tables_export_summary_and_breakdown() {
    let as_of = date_of(2025, time::Month::January, 10);
    let trades = [
        ScheduleNettingPosition::new(usd(100.0), usd(1e6), ScheduleAssetClass::InterestRate, 1.0),
        ScheduleNettingPosition::new(usd(-100.0), usd(1e6), ScheduleAssetClass::Equity, 1.0),
    ];
    let result = ScheduleImCalculator::from_registry_id("bcbs_iosco")
        .expect("registry")
        .calculate_netting_set_with_ngr(&trades, as_of)
        .expect("IM")
        .expect("nonempty");

    let table = result.to_table().expect("table");
    assert_eq!(
        names(&table),
        [
            "amount",
            "currency",
            "methodology",
            "mpor_days",
            "as_of",
            "approximation"
        ]
    );
    assert_eq!(*data(&table, "amount"), f64s(&[64_000.0]));
    assert_eq!(*data(&table, "currency"), strs(&["USD"]));
    assert_eq!(*data(&table, "methodology"), strs(&["schedule"]));
    assert_eq!(
        *data(&table, "mpor_days"),
        TableColumnData::Int64(vec![i64::from(result.mpor_days)])
    );
    assert_eq!(*data(&table, "as_of"), dates_col(&[as_of]));
    assert_eq!(
        *data(&table, "approximation"),
        TableColumnData::Boolean(vec![result.approximation])
    );

    let breakdown = result.to_breakdown_table().expect("breakdown");
    assert_eq!(names(&breakdown), ["risk_class", "amount", "currency"]);
    assert_eq!(breakdown.get_row_count(), result.breakdown.len());
    assert_eq!(
        *data(&breakdown, "risk_class"),
        TableColumnData::String(result.breakdown.keys().cloned().collect())
    );
    assert_eq!(
        *data(&breakdown, "amount"),
        TableColumnData::Float64(result.breakdown.values().map(Money::amount).collect())
    );

    let mut bare = result;
    bare.breakdown.clear();
    let empty = bare.to_breakdown_table().expect("empty breakdown");
    assert_eq!(empty.get_row_count(), 0);
    assert_eq!(names(&empty), ["risk_class", "amount", "currency"]);
}

#[test]
fn frtb_tables_export_totals_components_and_scenarios() {
    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 25_000.0)
        .expect("GIRR delta");
    sens.add_equity_curvature("ACME", 1, 70.0, -60.0)
        .expect("equity curvature");
    let result = FrtbSbaEngine::default().calculate(&sens).expect("FRTB");

    let summary = result.to_table().expect("summary");
    assert_eq!(
        names(&summary),
        ["total", "drc", "rrao", "binding_scenario"]
    );
    assert_eq!(summary.get_row_count(), 1);
    // Single factors, MAR21 5Y weighted delta 27,500 plus equity curvature 70.
    // Preserve the exact binary64 wire values. The nearest binary64 to 1.1
    // is slightly above 1.1, so its product with 25,000 rounds one ulp up.
    assert_eq!(*data(&summary, "total"), f64s(&[27570.000000000004]));
    assert_eq!(*data(&summary, "drc"), f64s(&[0.0]));
    assert_eq!(*data(&summary, "rrao"), f64s(&[0.0]));
    assert_eq!(*data(&summary, "binding_scenario"), strs(&["low"]));

    let breakdown = result.to_breakdown_table().expect("breakdown");
    assert_eq!(names(&breakdown), ["component", "risk_class", "charge"]);
    assert_eq!(breakdown.get_row_count(), 2);
    let TableColumnData::String(components) = data(&breakdown, "component") else {
        panic!("component column type");
    };
    let TableColumnData::String(classes) = data(&breakdown, "risk_class") else {
        panic!("risk_class column type");
    };
    let TableColumnData::Float64(charges) = data(&breakdown, "charge") else {
        panic!("charge column type");
    };
    let row = |component: &str, class: &str| {
        (0..breakdown.get_row_count())
            .find(|&i| components[i] == component && classes[i] == class)
            .map(|i| charges[i])
    };
    assert_eq!(row("delta", "girr"), Some(27500.000000000004));
    assert_eq!(row("curvature", "equity"), Some(70.0));
    // Components appear grouped in delta, vega, curvature order.
    let rank = |c: &String| match c.as_str() {
        "delta" => 0,
        "vega" => 1,
        "curvature" => 2,
        other => panic!("unexpected component {other:?}"),
    };
    assert!(components.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])));

    let scenarios = result.to_scenario_table().expect("scenarios");
    assert_eq!(names(&scenarios), ["scenario", "charge", "binding"]);
    assert_eq!(scenarios.get_row_count(), 3);
    assert_eq!(
        *data(&scenarios, "scenario"),
        strs(&["low", "medium", "high"])
    );
    assert_eq!(*data(&scenarios, "charge"), f64s(&[27570.000000000004; 3]));
    let TableColumnData::Boolean(flags) = data(&scenarios, "binding") else {
        panic!("binding column type");
    };
    assert_eq!(flags, &[true, false, false]);
    assert_eq!(result.total, 27570.000000000004);
}

fn power_trade(as_of: Date) -> SaCcrTrade {
    SaCcrTrade {
        trade_id: "POWER".into(),
        asset_class: SaCcrAssetClass::Commodity,
        supervisory_category: Some(SaCcrSupervisoryCategory::CommodityElectricity),
        option_maturity_date: None,
        notional: 1e6,
        start_date: as_of,
        end_date: date_of(2026, time::Month::January, 1),
        underlier: "POWER_NORTH".into(),
        hedging_set: "ENERGY".into(),
        direction: 1.0,
        supervisory_delta: 1.0,
        mtm: 0.0,
        is_option: false,
        option_type: None,
    }
}

#[test]
fn sa_ccr_trade_and_ead_tables_export_regulatory_vocabulary() {
    let as_of = date_of(2025, time::Month::January, 1);
    let trade = power_trade(as_of);
    let table = trade.to_table().expect("trade table");
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(
        names(&table),
        [
            "trade_id",
            "asset_class",
            "notional",
            "start_date",
            "end_date",
            "underlier",
            "hedging_set",
            "direction",
            "supervisory_delta",
            "mtm",
            "is_option",
            "option_type",
            "supervisory_category",
            "option_maturity_date",
        ]
    );
    assert_eq!(*data(&table, "trade_id"), strs(&["POWER"]));
    assert_eq!(*data(&table, "asset_class"), strs(&["commodity"]));
    assert_eq!(*data(&table, "notional"), f64s(&[1e6]));
    assert_eq!(*data(&table, "start_date"), dates_col(&[as_of]));
    assert_eq!(
        *data(&table, "end_date"),
        dates_col(&[date_of(2026, time::Month::January, 1)])
    );
    assert_eq!(
        *data(&table, "is_option"),
        TableColumnData::Boolean(vec![false])
    );
    assert_eq!(
        *data(&table, "option_type"),
        TableColumnData::NullableString(vec![None])
    );
    assert_eq!(
        *data(&table, "supervisory_category"),
        nstr(&["commodity_electricity"])
    );
    assert_eq!(
        *data(&table, "option_maturity_date"),
        TableColumnData::NullableDate(vec![None])
    );

    let mut option = trade.clone();
    option.is_option = true;
    option.option_type = Some(SaCcrOptionType::CallLong);
    option.option_maturity_date = Some(date_of(2025, time::Month::July, 1));
    let option_table = option.to_table().expect("option table");
    assert_eq!(*data(&option_table, "option_type"), nstr(&["call_long"]));
    assert_eq!(
        *data(&option_table, "option_maturity_date"),
        TableColumnData::NullableDate(vec![Some(date_of(2025, time::Month::July, 1))])
    );

    let config = SaCcrNettingSetConfig::unmargined(NettingSetId::bilateral("A", "CSA"), 0.0, as_of);
    let ead = SaCcrEngine::default()
        .calculate_ead(std::slice::from_ref(&trade), &config)
        .expect("EAD");
    let summary = ead.to_table().expect("ead table");
    assert_eq!(
        names(&summary),
        [
            "ead",
            "rc",
            "pfe",
            "multiplier",
            "add_on_aggregate",
            "alpha",
            "maturity_factor",
            "pre_cap_ead",
            "unmargined_cap",
            "is_capped",
        ]
    );
    assert_eq!(*data(&summary, "ead"), f64s(&[ead.ead]));
    assert_eq!(*data(&summary, "alpha"), f64s(&[1.4]));
    assert_eq!(*data(&summary, "pre_cap_ead"), f64s(&[ead.pre_cap_ead]));
    assert_eq!(
        *data(&summary, "unmargined_cap"),
        TableColumnData::NullableFloat64(vec![None])
    );
    assert_eq!(
        *data(&summary, "is_capped"),
        TableColumnData::Boolean(vec![false])
    );
    let TableColumnData::Float64(add_on) = data(&summary, "add_on_aggregate") else {
        panic!("add_on column type");
    };
    // Electricity carries a 40% supervisory factor on a one-year adjusted notional.
    assert!((add_on[0] - 400_000.0).abs() < 1e-8);

    // High-threshold margined netting set triggers the unmargined cap.
    let margined_config = SaCcrNettingSetConfig::margined(
        NettingSetId::bilateral("A", "CSA"),
        0.0,
        2_000_000.0,
        0.0,
        0.0,
        10,
        as_of,
    );
    let capped_ead = SaCcrEngine::default()
        .calculate_ead(std::slice::from_ref(&trade), &margined_config)
        .expect("capped EAD");
    let capped_summary = capped_ead.to_table().expect("capped ead table");
    assert_eq!(
        *data(&capped_summary, "unmargined_cap"),
        nf64(&[capped_ead.unmargined_cap.expect("margined cap present")])
    );
    assert_eq!(
        *data(&capped_summary, "is_capped"),
        TableColumnData::Boolean(vec![true])
    );

    let add_ons = ead.to_add_on_table().expect("add-on table");
    assert_eq!(names(&add_ons), ["asset_class", "add_on"]);
    assert_eq!(*data(&add_ons, "asset_class"), strs(&["commodity"]));
    assert_eq!(
        *data(&add_ons, "add_on"),
        f64s(&[ead.add_on_by_asset_class[&SaCcrAssetClass::Commodity]])
    );
}

#[test]
fn csa_table_exports_vm_terms_and_nulls_missing_im() {
    let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
    let im = csa.im_params.clone().expect("regulatory CSA has IM");
    let table = csa.to_table().expect("table");
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(
        names(&table),
        [
            "id",
            "base_currency",
            "calendar_id",
            "collateral_curve_id",
            "vm_threshold",
            "vm_mta",
            "vm_rounding",
            "vm_independent_amount",
            "vm_frequency",
            "vm_settlement_lag",
            "requires_im",
            "im_methodology",
            "im_mpor_days",
            "im_threshold",
            "im_mta",
            "im_segregated",
        ]
    );
    assert_eq!(*data(&table, "id"), strs(&["USD-REGULATORY-CSA"]));
    assert_eq!(*data(&table, "base_currency"), strs(&["USD"]));
    assert_eq!(*data(&table, "collateral_curve_id"), strs(&["USD-OIS"]));
    assert_eq!(*data(&table, "vm_threshold"), f64s(&[0.0]));
    assert_eq!(*data(&table, "vm_mta"), f64s(&[csa.vm_params.mta.amount()]));
    assert_eq!(
        *data(&table, "vm_frequency"),
        strs(&[csa.vm_params.frequency.to_string().as_str()])
    );
    assert_eq!(
        *data(&table, "vm_settlement_lag"),
        TableColumnData::Int64(vec![i64::from(csa.vm_params.settlement_lag)])
    );
    assert_eq!(
        *data(&table, "requires_im"),
        TableColumnData::Boolean(vec![true])
    );
    assert_eq!(
        *data(&table, "im_methodology"),
        nstr(&[im.methodology.to_string().as_str()])
    );
    assert_eq!(
        *data(&table, "im_mpor_days"),
        TableColumnData::NullableInt64(vec![Some(i64::from(im.mpor_days))])
    );
    assert_eq!(
        *data(&table, "im_threshold"),
        nf64(&[im.threshold.amount()])
    );
    assert_eq!(
        *data(&table, "im_segregated"),
        TableColumnData::NullableBoolean(vec![Some(im.segregated)])
    );

    let mut vm_only = csa;
    vm_only.im_params = None;
    let table = vm_only.to_table().expect("vm-only table");
    assert_eq!(
        *data(&table, "requires_im"),
        TableColumnData::Boolean(vec![false])
    );
    assert_eq!(
        *data(&table, "im_methodology"),
        TableColumnData::NullableString(vec![None])
    );
    assert_eq!(
        *data(&table, "im_mpor_days"),
        TableColumnData::NullableInt64(vec![None])
    );
    for column in ["im_threshold", "im_mta"] {
        assert_eq!(
            *data(&table, column),
            TableColumnData::NullableFloat64(vec![None])
        );
    }
    assert_eq!(
        *data(&table, "im_segregated"),
        TableColumnData::NullableBoolean(vec![None])
    );
}

fn two_class_schedule() -> EligibleCollateralSchedule {
    let mut corporate =
        CollateralEligibility::corporate_bonds(0.08, "BBB").expect("valid corporate haircut");
    corporate.concentration_limit = Some(0.4);
    corporate.maturity_constraints =
        Some(MaturityConstraints::max_maturity(10.0).expect("valid max maturity"));
    EligibleCollateralSchedule {
        eligible: vec![CollateralEligibility::cash(), corporate],
        default_haircut: None,
    }
}

#[test]
fn collateral_schedule_and_breach_tables_follow_agreement_order() {
    let schedule = two_class_schedule();
    let table = schedule.to_table().expect("schedule table");
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        names(&table),
        [
            "asset_class",
            "min_rating",
            "min_remaining_years",
            "max_remaining_years",
            "haircut",
            "fx_haircut_addon",
            "concentration_limit",
        ]
    );
    assert_eq!(
        *data(&table, "asset_class"),
        strs(&["cash", "corporate_bonds"])
    );
    assert_eq!(
        *data(&table, "min_rating"),
        TableColumnData::NullableString(vec![None, Some("BBB".into())])
    );
    assert_eq!(
        *data(&table, "min_remaining_years"),
        TableColumnData::NullableFloat64(vec![None, None])
    );
    assert_eq!(
        *data(&table, "max_remaining_years"),
        TableColumnData::NullableFloat64(vec![None, Some(10.0)])
    );
    assert_eq!(
        *data(&table, "haircut"),
        f64s(&[schedule.eligible[0].haircut, 0.08])
    );
    assert_eq!(
        *data(&table, "concentration_limit"),
        TableColumnData::NullableFloat64(vec![None, Some(0.4)])
    );

    let breaches = schedule
        .check_concentration_limits(&[
            (CollateralAssetClass::Cash, 50.0),
            (CollateralAssetClass::CorporateBonds, 50.0),
        ])
        .expect("valid allocations");
    assert_eq!(breaches.len(), 1);
    let table = ConcentrationBreach::to_table(&breaches).expect("breach table");
    assert_eq!(
        names(&table),
        ["asset_class", "fraction", "limit", "excess"]
    );
    assert_eq!(*data(&table, "asset_class"), strs(&["corporate_bonds"]));
    assert_eq!(*data(&table, "fraction"), f64s(&[0.5]));
    assert_eq!(*data(&table, "limit"), f64s(&[0.4]));
    let TableColumnData::Float64(excess) = data(&table, "excess") else {
        panic!("excess column type");
    };
    assert!((excess[0] - 0.1).abs() < 1e-12);

    let none = ConcentrationBreach::to_table(&[]).expect("no breaches");
    assert_eq!(none.get_row_count(), 0);
    assert_eq!(none.get_columns().len(), 4);
}

fn xva_result() -> XvaResult {
    XvaResult {
        cva: 1_200.0,
        dva: None,
        fva: Some(f64::NAN),
        mva: Some(300.0),
        mva_detail: None,
        total_xva: 1_500.0,
        epe_profile: vec![(0.5, 10.0), (1.0, 20.0)],
        ene_profile: vec![(0.5, 4.0), (1.0, 6.0)],
        max_epe: 20.0,
        effective_epe_profile: vec![(0.5, 10.0), (1.0, 20.0)],
        effective_epe: 15.0,
        cva_rows: Vec::new(),
        dva_rows: None,
        fva_rows: None,
        meta: Default::default(),
    }
}

#[test]
fn xva_tables_null_missing_adjustments_and_align_profiles() {
    let result = xva_result();
    let table = result.to_table().expect("summary");
    assert_eq!(
        names(&table),
        [
            "cva",
            "dva",
            "fva",
            "mva",
            "total_xva",
            "max_epe",
            "effective_epe"
        ]
    );
    assert_eq!(*data(&table, "cva"), f64s(&[1_200.0]));
    assert_eq!(
        *data(&table, "dva"),
        TableColumnData::NullableFloat64(vec![None])
    );
    // Present non-finite floats remain distinct from Arrow null (`None`).
    assert!(
        matches!(
            data(&table, "fva"),
            TableColumnData::NullableFloat64(vals) if matches!(vals.as_slice(), [Some(x)] if x.is_nan())
        ),
        "expected Some(NaN) for present fva, got {:?}",
        data(&table, "fva")
    );
    assert_eq!(*data(&table, "mva"), nf64(&[300.0]));
    assert_eq!(*data(&table, "total_xva"), f64s(&[1_500.0]));
    assert_eq!(*data(&table, "max_epe"), f64s(&[20.0]));
    assert_eq!(*data(&table, "effective_epe"), f64s(&[15.0]));

    let profiles = result.to_profiles_table().expect("profiles");
    assert_eq!(names(&profiles), ["times", "epe", "ene", "effective_epe"]);
    assert_eq!(profiles.get_row_count(), 2);
    assert_eq!(*data(&profiles, "times"), f64s(&[0.5, 1.0]));
    assert_eq!(*data(&profiles, "epe"), f64s(&[10.0, 20.0]));
    assert_eq!(*data(&profiles, "ene"), f64s(&[4.0, 6.0]));
    assert_eq!(*data(&profiles, "effective_epe"), f64s(&[10.0, 20.0]));

    let mut ragged = result.clone();
    ragged.ene_profile.pop();
    let err = ragged.to_profiles_table().expect_err("misaligned profiles");
    assert!(err.to_string().contains("column 'ene'"), "{err}");

    let mut misaligned_ene = result.clone();
    misaligned_ene.ene_profile[1].0 = 1.5;
    let err = misaligned_ene
        .to_profiles_table()
        .expect_err("same-length misaligned ene times must fail");
    assert!(err.to_string().contains("time-axis mismatch"), "{err}");

    let mut misaligned_eff = result.clone();
    misaligned_eff.effective_epe_profile[1].0 = 1.5;
    let err = misaligned_eff
        .to_profiles_table()
        .expect_err("same-length misaligned effective_epe times must fail");
    assert!(err.to_string().contains("time-axis mismatch"), "{err}");

    let mut nan_time = result;
    nan_time.epe_profile[0].0 = f64::NAN;
    assert!(nan_time.to_profiles_table().is_err());
}

#[test]
fn collateral_metric_tables_export_derived_values() {
    let util = MarginUtilization::new(usd(8_000_000.0), usd(10_000_000.0)).expect("util");
    let table = util.to_table().expect("utilization");
    assert_eq!(
        names(&table),
        [
            "posted",
            "required",
            "ratio",
            "shortfall",
            "is_adequate",
            "currency"
        ]
    );
    assert_eq!(*data(&table, "ratio"), f64s(&[0.8]));
    assert_eq!(*data(&table, "shortfall"), f64s(&[2_000_000.0]));
    assert_eq!(
        *data(&table, "is_adequate"),
        TableColumnData::Boolean(vec![false])
    );
    assert_eq!(*data(&table, "currency"), strs(&["USD"]));
    let covered = MarginUtilization::new(usd(5.0), usd(0.0))
        .expect("util")
        .to_table()
        .expect("table");
    assert_eq!(*data(&covered, "ratio"), f64s(&[f64::INFINITY]));
    assert_eq!(*data(&covered, "shortfall"), f64s(&[0.0]));
    assert_eq!(
        *data(&covered, "is_adequate"),
        TableColumnData::Boolean(vec![true])
    );
    // A hand-assembled utilization whose shortfall overflows the decimal range fails.
    let broken = MarginUtilization {
        posted: Money::new(-5e28, Currency::USD).expect("finite"),
        required: Money::new(5e28, Currency::USD).expect("finite"),
        ratio: 0.0,
    };
    assert!(broken.to_table().is_err());

    let excess = ExcessCollateral::new(usd(95.0), usd(100.0)).expect("excess");
    let table = excess.to_table().expect("excess table");
    assert_eq!(
        names(&table),
        [
            "collateral_value",
            "required_value",
            "excess",
            "excess_fraction",
            "has_excess",
            "has_shortfall",
            "currency",
        ]
    );
    assert_eq!(*data(&table, "excess"), f64s(&[-5.0]));
    assert_eq!(*data(&table, "excess_fraction"), f64s(&[-0.05]));
    assert_eq!(
        *data(&table, "has_excess"),
        TableColumnData::Boolean(vec![false])
    );
    assert_eq!(
        *data(&table, "has_shortfall"),
        TableColumnData::Boolean(vec![true])
    );

    let funding = MarginFundingCost::calculate(usd(50_000_000.0), 0.05, 0.03).expect("funding");
    let table = funding.to_table().expect("funding table");
    assert_eq!(
        names(&table),
        [
            "margin_posted",
            "funding_rate",
            "collateral_rate",
            "spread_rate",
            "annual_cost",
            "currency",
        ]
    );
    let TableColumnData::Float64(spread) = data(&table, "spread_rate") else {
        panic!("spread column type");
    };
    assert!((spread[0] - 0.02).abs() < 1e-15);
    let TableColumnData::Float64(cost) = data(&table, "annual_cost") else {
        panic!("cost column type");
    };
    assert!((cost[0] - 1_000_000.0).abs() < 1e-6);

    let haircut = Haircut01::calculate(usd(10_000_000.0), 0.02).expect("haircut01");
    let table = haircut.to_table().expect("haircut table");
    assert_eq!(
        names(&table),
        [
            "collateral_value",
            "current_haircut",
            "haircut_bp",
            "pv_change",
            "currency"
        ]
    );
    assert_eq!(*data(&table, "haircut_bp"), f64s(&[200.0]));
    let TableColumnData::Float64(pv) = data(&table, "pv_change") else {
        panic!("pv column type");
    };
    assert!((pv[0] - 1_000.0).abs() < 1e-9);
}

#[test]
fn exposure_profile_round_trips_rows_into_table_with_metadata() {
    let as_of = date_of(2025, time::Month::January, 10);
    let later = date_of(2026, time::Month::January, 10);
    let rows = [
        ExposureRow {
            time: 0.0,
            date: as_of,
            mtm: 1_000.0,
            epe: 1_000.0,
            ene: 0.0,
        },
        ExposureRow {
            time: 1.0,
            date: later,
            mtm: -200.0,
            epe: 300.0,
            ene: 500.0,
        },
    ];
    let basis = ExposureBasis::External {
        source_id: "desk-run".into(),
        policy_id: "unsecured".into(),
    };
    let diagnostics = ExposureDiagnostics {
        total_time_points: 2,
        ..Default::default()
    };
    let profile = ExposureProfile::from_rows(
        as_of,
        Currency::USD,
        basis.clone(),
        diagnostics.clone(),
        &rows,
    )
    .expect("profile");
    assert_eq!(profile.dates, [as_of, later]);

    let table = profile.to_table().expect("table");
    assert_eq!(
        names(&table),
        ["times", "dates", "mtm_values", "epe", "ene"]
    );
    assert_eq!(*data(&table, "times"), f64s(&[0.0, 1.0]));
    assert_eq!(
        *data(&table, "dates"),
        TableColumnData::Date(vec![as_of, later])
    );
    assert_eq!(*data(&table, "mtm_values"), f64s(&[1_000.0, -200.0]));
    assert_eq!(*data(&table, "epe"), f64s(&[1_000.0, 300.0]));
    assert_eq!(*data(&table, "ene"), f64s(&[0.0, 500.0]));
    assert_eq!(
        table
            .get_metadata()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["as_of", "currency", "basis", "diagnostics"]
    );
    assert_eq!(
        table.get_metadata()["as_of"],
        serde_json::json!("2025-01-10")
    );
    assert_eq!(table.get_metadata()["currency"], serde_json::json!("USD"));
    assert_eq!(
        table.get_metadata()["basis"]["kind"],
        serde_json::json!("external")
    );
    assert_eq!(
        table.get_metadata()["basis"]["source_id"],
        serde_json::json!("desk-run")
    );
    assert_eq!(
        table.get_metadata()["diagnostics"]["total_time_points"],
        serde_json::json!(2)
    );

    let wrong_count = ExposureDiagnostics {
        total_time_points: 3,
        ..Default::default()
    };
    assert!(
        ExposureProfile::from_rows(as_of, Currency::USD, basis.clone(), wrong_count, &rows)
            .is_err()
    );
    let mut negative = rows;
    negative[1].epe = -1.0;
    assert!(
        ExposureProfile::from_rows(as_of, Currency::USD, basis, diagnostics, &negative).is_err()
    );
}

#[test]
fn im_profile_table_derives_act365_times_from_dates() {
    let as_of = date_of(2025, time::Month::January, 1);
    let mid = date_of(2025, time::Month::July, 2);
    let end = date_of(2026, time::Month::January, 1);
    let profile = ImProfile {
        as_of,
        currency: Currency::USD,
        basis: ImProjectionBasis::External {
            source_id: "simm-run".into(),
            netting_set: NettingSetId::bilateral("BANK", "CSA-1"),
        },
        dates: vec![as_of, mid, end],
        im_values: vec![1_000.0, 600.0, 0.0],
    };
    profile.validate().expect("valid profile");
    let table = profile.to_table().expect("table");
    assert_eq!(names(&table), ["times", "date", "im"]);
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(
        *data(&table, "times"),
        f64s(&[0.0, 0.4986301369863014, 1.0])
    );
    assert_eq!(
        *data(&table, "date"),
        TableColumnData::Date(vec![as_of, mid, end])
    );
    assert_eq!(*data(&table, "im"), f64s(&[1_000.0, 600.0, 0.0]));

    let mut ragged = profile;
    ragged.im_values.pop();
    assert!(ragged.to_table().is_err());
}

#[test]
fn im_collateral_table_exports_one_account_row() {
    let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
    let usd = |amount: f64| Money::new(amount, Currency::USD).expect("money");
    // The regulatory CSA allows a USD 50m IM threshold: USD 60m of gross IM
    // against USD 2m already posted leaves 10m required and an 8m transfer.
    let result = csa
        .apply_im_terms(usd(60_000_000.0), usd(2_000_000.0))
        .expect("IM terms");
    let table = result.to_table().expect("table");
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(
        names(&table),
        [
            "gross_initial_margin",
            "required_collateral",
            "current_collateral",
            "transfer",
            "segregated",
            "currency",
        ]
    );
    assert_eq!(*data(&table, "gross_initial_margin"), f64s(&[60_000_000.0]));
    assert_eq!(*data(&table, "required_collateral"), f64s(&[10_000_000.0]));
    assert_eq!(*data(&table, "current_collateral"), f64s(&[2_000_000.0]));
    assert_eq!(*data(&table, "transfer"), f64s(&[8_000_000.0]));
    assert_eq!(
        *data(&table, "segregated"),
        TableColumnData::Boolean(vec![result.segregated])
    );
    assert_eq!(*data(&table, "currency"), strs(&["USD"]));
}

#[test]
fn mva_result_table_exports_interval_factors_with_civil_dates() {
    let as_of = date!(2025 - 01 - 01);
    let mid = date!(2025 - 07 - 02);
    let end = date!(2026 - 01 - 01);
    let discount =
        DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("flat discount");
    let spread = MarginFundingSpread::Dated {
        knots: vec![(as_of, 0.0), (mid, 49.863013698630134), (end, 100.0)],
    };
    let im = ImProfile {
        as_of,
        currency: Currency::USD,
        basis: ImProjectionBasis::External {
            source_id: "simm-run".into(),
            netting_set: NettingSetId::bilateral("BANK", "CSA-1"),
        },
        dates: vec![as_of, end],
        im_values: vec![100.0, 0.0],
    };
    let result = compute_mva(&im, &spread, &discount, None).expect("mva");
    let table = result.to_table().expect("mva table");

    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        names(&table),
        [
            "start_date",
            "start_expected_im",
            "start_spread_bp",
            "start_discount_factor",
            "start_own_survival",
            "start_counterparty_survival",
            "end_date",
            "end_expected_im",
            "end_spread_bp",
            "end_discount_factor",
            "end_own_survival",
            "end_counterparty_survival",
            "years",
            "contribution",
        ]
    );
    assert_eq!(*data(&table, "start_date"), dates_col(&[as_of, mid]));
    assert_eq!(*data(&table, "end_date"), dates_col(&[mid, end]));
    assert_eq!(*data(&table, "start_discount_factor"), f64s(&[1.0, 1.0]));
    assert_eq!(*data(&table, "start_own_survival"), f64s(&[1.0, 1.0]));
    assert_eq!(
        *data(&table, "start_counterparty_survival"),
        f64s(&[1.0, 1.0])
    );
    assert_eq!(*data(&table, "end_discount_factor"), f64s(&[1.0, 1.0]));
    assert_eq!(*data(&table, "end_own_survival"), f64s(&[1.0, 1.0]));
    assert_eq!(
        *data(&table, "end_counterparty_survival"),
        f64s(&[1.0, 1.0])
    );
    let TableColumnData::Float64(contributions) = data(&table, "contribution") else {
        panic!("contribution column type");
    };
    assert!((contributions[0] - 0.08299086843676926).abs() < 1e-15);
    assert!((contributions[1] - 0.0836757982298974).abs() < 1e-15);
}
