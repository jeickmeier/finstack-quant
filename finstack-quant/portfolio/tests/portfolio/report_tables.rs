//! Table contracts of portfolio report exports.
//!
//! Each report is produced by its real engine where one exists, and every
//! test checks column names and order, row counts, column types, and the
//! cell values derived from the report.

use crate::common::{base_date, market_with_usd};
use finstack_quant_attribution::AttributionMethod;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::contract::ValidationReport;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_factor::{
    BumpSizeConfig, DependencyFilter, FactorCovarianceMatrix, FactorDefinition, FactorId,
    FactorModelConfig, FactorType, MappingRule, MarketMapping, MatchingConfig, RiskMeasure,
    UnmatchedPolicy,
};
use finstack_quant_margin::regulatory::frtb::FrtbSensitivities;
use finstack_quant_margin::types::{ImMethodology, NettingSetId};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::allocation::{WeightAllocationSpec, allocate_weights};
use finstack_quant_portfolio::attribution::{AttributionPeriodConfig, ReportingBasis};
use finstack_quant_portfolio::book::Book;
use finstack_quant_portfolio::brinson::{
    BrinsonPeriodResult, SectorEffect, SectorPeriod, brinson_fachler, carino_link,
};
use finstack_quant_portfolio::cashflows::{
    CashflowAggregationOptions, CashflowExtractionIssue, aggregate_full_cashflows,
};
use finstack_quant_portfolio::excess_return::{
    CellConfig, ExcessReturnPosition, ReferenceReturn, cell_returns_from_reference, excess_returns,
};
use finstack_quant_portfolio::factor_brinson::{FactorBrinsonInput, factor_brinson_attribution};
use finstack_quant_portfolio::factor_model::{
    FactorModel, PositionChange, build_credit_vol_report,
};
use finstack_quant_portfolio::fi_attribution::{
    FiAttributionConfig, FiPositionSnapshot, FiQuote, FiQuoteLeg, campisi_attribution,
    campisi_carino_link,
};
use finstack_quant_portfolio::frtb::{
    CsrQuoteDelta, GirrQuoteDelta, PortfolioFrtbConfig, PortfolioFrtbSensitivitiesResult,
    portfolio_frtb_sensitivities,
};
use finstack_quant_portfolio::grid_attribution::{
    GridPosition, grid_attribution, grid_carino_link,
};
use finstack_quant_portfolio::margin::{NettingSetMargin, PortfolioMarginResult};
use finstack_quant_portfolio::materialization::{MaterializationPhases, MaterializationReport};
use finstack_quant_portfolio::metrics::{AggregatedMetric, PortfolioMetrics, PositionMetrics};
use finstack_quant_portfolio::optimization::{
    MetricExpr, Objective, PerPositionMetric, PortfolioOptimizationProblem, optimize,
};
use finstack_quant_portfolio::performance::twrr_linked;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::primitive::primitive_exposures;
use finstack_quant_portfolio::replay::{
    ReplayConfig, ReplayMode, ReplayTimeline, replay_portfolio,
};
use finstack_quant_portfolio::scenarios::{ScenarioPnlBatchItem, scenario_pnl};
use finstack_quant_portfolio::sensitivity::{FactorPnlProfile, compute_pnl_profiles};
use finstack_quant_portfolio::types::{Entity, EntityId, PositionId};
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use time::Duration;
use time::macros::date;

// ---------------------------------------------------------------------------
// Table accessors
// ---------------------------------------------------------------------------

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn assert_shape(table: &TableEnvelope, columns: &[&str], rows: usize) {
    assert_eq!(names(table), columns);
    assert_eq!(table.get_row_count(), rows);
    assert!(
        table.get_columns().iter().all(|c| c.len() == rows),
        "every column must have {rows} rows"
    );
    assert!(table.get_metadata().is_empty());
}

fn data<'a>(table: &'a TableEnvelope, name: &str) -> &'a TableColumnData {
    &table
        .column(name)
        .unwrap_or_else(|| panic!("missing column {name}"))
        .data
}

/// Text cells; nullable text columns must be fully populated.
fn text(table: &TableEnvelope, name: &str) -> Vec<String> {
    match data(table, name) {
        TableColumnData::String(values) => values.clone(),
        TableColumnData::NullableString(values) => values
            .iter()
            .map(|v| v.clone().unwrap_or_else(|| panic!("null in {name}")))
            .collect(),
        other => panic!("{name} is not text: {other:?}"),
    }
}

fn opt_text<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<String>] {
    match data(table, name) {
        TableColumnData::NullableString(values) => values,
        other => panic!("{name} is not NullableString: {other:?}"),
    }
}

fn float<'a>(table: &'a TableEnvelope, name: &str) -> &'a [f64] {
    match data(table, name) {
        TableColumnData::Float64(values) => values,
        other => panic!("{name} is not Float64: {other:?}"),
    }
}

fn opt_float<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<f64>] {
    match data(table, name) {
        TableColumnData::NullableFloat64(values) => values,
        other => panic!("{name} is not NullableFloat64: {other:?}"),
    }
}

fn opt_int<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<i64>] {
    match data(table, name) {
        TableColumnData::NullableInt64(values) => values,
        other => panic!("{name} is not NullableInt64: {other:?}"),
    }
}

fn opt_bool<'a>(table: &'a TableEnvelope, name: &str) -> &'a [Option<bool>] {
    match data(table, name) {
        TableColumnData::NullableBoolean(values) => values,
        other => panic!("{name} is not NullableBoolean: {other:?}"),
    }
}

fn some_all<T: Copy>(values: impl IntoIterator<Item = T>) -> Vec<Option<T>> {
    values.into_iter().map(Some).collect()
}

/// Finite values become cells; non-finite values become nulls.
fn finite(values: impl IntoIterator<Item = f64>) -> Vec<Option<f64>> {
    values
        .into_iter()
        .map(|v| v.is_finite().then_some(v))
        .collect()
}

// ---------------------------------------------------------------------------
// Portfolio fixtures
// ---------------------------------------------------------------------------

fn deposit(id: &str, notional: f64, days: i64) -> Deposit {
    let as_of = base_date();
    Deposit::builder()
        .id(id.into())
        .notional(Money::new(notional, Currency::USD).expect("money"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(days))
        .day_count(DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::new(45, 3)))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deposit")
}

/// Two USD deposits held by one entity, valued on the flat `USD` curve.
fn deposit_portfolio() -> Portfolio {
    let position = |pid: &str, iid: &str, notional, days| {
        Position::new(
            pid,
            "ENTITY_A",
            iid,
            Arc::new(deposit(iid, notional, days)),
            1.0,
            PositionUnit::Units,
        )
        .expect("position")
    };
    Portfolio::builder("TABLES")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("ENTITY_A"))
        .position(position("POS_1", "DEP_1", 1_000_000.0, 30))
        .position(position("POS_2", "DEP_2", 2_000_000.0, 60))
        .build()
        .expect("portfolio")
}

fn usd_market_at_rate(as_of: Date, rate_bp: f64) -> MarketContext {
    let rate = rate_bp / 10_000.0;
    let curve = DiscountCurve::builder("USD")
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (1.0, (-rate).exp()),
            (5.0, (-rate * 5.0).exp()),
            (30.0, (-rate * 30.0).exp()),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new().insert(curve).expect("market")
}

// ---------------------------------------------------------------------------
// Portfolio positions and cashflows
// ---------------------------------------------------------------------------

#[test]
fn positions_table_lists_positions_with_units_and_books() {
    let units = Position::new(
        "POS_1",
        "ENTITY_A",
        "DEP_1",
        Arc::new(deposit("DEP_1", 1_000_000.0, 30)),
        1.0,
        PositionUnit::Units,
    )
    .expect("position")
    .with_book("DESK");
    let notional = Position::new(
        "POS_2",
        "ENTITY_B",
        "DEP_2",
        Arc::new(deposit("DEP_2", 2_000_000.0, 60)),
        2.5,
        PositionUnit::Notional(Some(Currency::USD)),
    )
    .expect("position");
    let portfolio = Portfolio::builder("BOOKED")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("ENTITY_A"))
        .entity(Entity::new("ENTITY_B"))
        .book(Book::new("DESK", None))
        .position(units)
        .position(notional)
        .build()
        .expect("portfolio");

    let table = portfolio.to_positions_table().expect("positions table");
    assert_shape(
        &table,
        &[
            "position_id",
            "entity_id",
            "instrument_id",
            "instrument_type",
            "quantity",
            "unit",
            "book_id",
        ],
        2,
    );
    assert_eq!(text(&table, "position_id"), ["POS_1", "POS_2"]);
    assert_eq!(text(&table, "entity_id"), ["ENTITY_A", "ENTITY_B"]);
    assert_eq!(text(&table, "instrument_id"), ["DEP_1", "DEP_2"]);
    let deposit_type = InstrumentType::Deposit.to_string();
    assert_eq!(
        text(&table, "instrument_type"),
        [deposit_type.clone(), deposit_type]
    );
    assert_eq!(float(&table, "quantity"), [1.0, 2.5]);
    // Unit variants serialize to their snake_case label, or JSON for payloads.
    assert_eq!(
        text(&table, "unit"),
        ["units".to_owned(), json!({"notional": "USD"}).to_string()]
    );
    assert_eq!(opt_text(&table, "book_id"), [Some("DESK".to_owned()), None]);
}

#[test]
fn cashflow_tables_export_events_issues_and_base_collapse() {
    let portfolio = deposit_portfolio();
    let market = market_with_usd();
    let mut cashflows = aggregate_full_cashflows(
        &portfolio,
        &market,
        portfolio.as_of,
        true,
        &CashflowAggregationOptions::default(),
    )
    .expect("cashflows");
    let events = cashflows.events.clone();
    assert!(!events.is_empty());

    let summary = cashflows.to_position_table().expect("position table");
    assert_shape(
        &summary,
        &[
            "position_id",
            "instrument_id",
            "instrument_type",
            "representation",
            "event_count",
        ],
        2,
    );
    assert_eq!(text(&summary, "position_id"), ["POS_1", "POS_2"]);
    assert_eq!(text(&summary, "instrument_id"), ["DEP_1", "DEP_2"]);
    assert_eq!(
        text(&summary, "representation"),
        ["contractual", "contractual"]
    );
    assert_eq!(
        data(&summary, "event_count"),
        &TableColumnData::Int64(
            cashflows
                .position_summaries
                .values()
                .map(|s| i64::try_from(s.event_count).expect("count"))
                .collect()
        )
    );

    let table = cashflows.to_table().expect("events table");
    assert_shape(
        &table,
        &[
            "position_id",
            "instrument_id",
            "instrument_type",
            "date",
            "amount",
            "currency",
            "kind",
            "reset_date",
            "accrual_factor",
            "rate",
        ],
        events.len(),
    );
    assert_eq!(
        text(&table, "position_id"),
        events
            .iter()
            .map(|e| e.position_id.to_string())
            .collect::<Vec<_>>()
    );
    assert!(
        text(&table, "position_id")
            .iter()
            .all(|id| id == "POS_1" || id == "POS_2")
    );
    let TableColumnData::Date(dates) = data(&table, "date") else {
        panic!("date column must be Date");
    };
    assert_eq!(dates, &events.iter().map(|e| e.date).collect::<Vec<_>>());
    assert!(dates.windows(2).all(|w| w[0] <= w[1]), "payment-date order");
    assert_eq!(
        float(&table, "amount"),
        events.iter().map(|e| e.amount.amount()).collect::<Vec<_>>()
    );
    assert!(text(&table, "currency").iter().all(|c| c == "USD"));
    assert_eq!(
        text(&table, "kind"),
        events
            .iter()
            .map(|e| e.kind.to_string())
            .collect::<Vec<_>>()
    );
    assert!(matches!(
        data(&table, "reset_date"),
        TableColumnData::NullableDate(_)
    ));
    assert_eq!(
        opt_float(&table, "rate"),
        events.iter().map(|e| e.rate).collect::<Vec<_>>()
    );

    let issues = cashflows.to_issues_table().expect("issues table");
    let issue_columns = ["position_id", "instrument_id", "instrument_type", "message"];
    assert_shape(&issues, &issue_columns, 0);
    cashflows.issues.push(CashflowExtractionIssue {
        position_id: PositionId::new("POS_X"),
        instrument_id: "INST_X".to_owned(),
        instrument_type: InstrumentType::Deposit,
        message: "schedule unavailable".to_owned(),
    });
    let issues = cashflows.to_issues_table().expect("issues table");
    assert_shape(&issues, &issue_columns, 1);
    assert_eq!(text(&issues, "position_id"), ["POS_X"]);
    assert_eq!(text(&issues, "instrument_id"), ["INST_X"]);
    assert_eq!(text(&issues, "instrument_type"), [deposit_type_label()]);
    assert_eq!(text(&issues, "message"), ["schedule unavailable"]);

    let collapsed = cashflows
        .collapse_to_base_by_date_kind_table(&market, Currency::USD, base_date(), &HashMap::new())
        .expect("collapsed table");
    let keyed = cashflows
        .collapse_to_base_by_date_kind(&market, Currency::USD, base_date(), &HashMap::new())
        .expect("collapsed");
    let rows: usize = keyed.values().map(IndexMap::len).sum();
    assert_shape(&collapsed, &["date", "kind", "amount", "currency"], rows);
    assert!(rows > 0);
    assert!(text(&collapsed, "currency").iter().all(|c| c == "USD"));
    let collapsed_total: f64 = float(&collapsed, "amount").iter().sum();
    let event_total: f64 = events.iter().map(|e| e.amount.amount()).sum();
    assert!((collapsed_total - event_total).abs() < 1e-6);

    assert!(
        cashflows
            .collapse_to_base_by_date_kind_table(
                &market,
                Currency::EUR,
                base_date(),
                &HashMap::new()
            )
            .is_err(),
        "collapsing USD flows into EUR without FX must fail"
    );
}

fn deposit_type_label() -> String {
    InstrumentType::Deposit.to_string()
}

#[test]
fn primitive_exposure_tables_export_aggregates_and_paths() {
    let portfolio = deposit_portfolio();
    let report = primitive_exposures(
        &portfolio,
        &market_with_usd(),
        &FinstackConfig::default(),
        &[],
    )
    .expect("exposures");
    assert!(!report.aggregates.is_empty());
    assert!(!report.paths.is_empty());

    let table = report.to_table().expect("aggregate table");
    assert_shape(
        &table,
        &[
            "instrument_id",
            "instrument_type",
            "net_quantity",
            "gross_quantity",
            "net_value",
            "gross_value",
            "currency",
        ],
        report.aggregates.len(),
    );
    let aggregates = &report.aggregates;
    assert_eq!(
        text(&table, "instrument_id"),
        aggregates
            .iter()
            .map(|a| a.instrument_id.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(&table, "net_quantity"),
        finite(aggregates.iter().map(|a| a.net_quantity))
    );
    assert_eq!(
        opt_float(&table, "gross_value"),
        finite(aggregates.iter().map(|a| a.gross_value.amount()))
    );
    assert!(text(&table, "currency").iter().all(|c| c == "USD"));

    let paths = report.to_paths_table().expect("paths table");
    assert_shape(
        &paths,
        &[
            "position_id",
            "path",
            "instrument_id",
            "instrument_type",
            "quantity",
            "value",
            "currency",
        ],
        report.paths.len(),
    );
    assert_eq!(
        text(&paths, "path"),
        report
            .paths
            .iter()
            .map(|p| p.path.join("/"))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(&paths, "value"),
        finite(report.paths.iter().map(|p| p.value.amount()))
    );
    assert!(
        text(&paths, "position_id")
            .iter()
            .all(|id| id == "POS_1" || id == "POS_2")
    );
}

// ---------------------------------------------------------------------------
// Scenario, replay, and attribution
// ---------------------------------------------------------------------------

#[test]
fn scenario_pnl_tables_carry_per_position_pnl() {
    let portfolio = deposit_portfolio();
    let scenario = ScenarioSpec {
        id: "up100".to_owned(),
        name: Some("Rates +100 bp".to_owned()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let item = scenario_pnl(
        &portfolio,
        &[scenario],
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .expect("scenario pnl")
    .remove(0);

    let expected_pnl = finite(item.pnl.by_position.values().map(Money::amount));
    assert!(expected_pnl.iter().all(|p| p.is_some_and(|v| v < 0.0)));

    let table = item.pnl.to_table().expect("pnl table");
    assert_shape(&table, &["position_id", "pnl"], 2);
    assert_eq!(text(&table, "position_id"), ["POS_1", "POS_2"]);
    assert_eq!(opt_float(&table, "pnl"), expected_pnl);

    let batch = item.to_table().expect("batch table");
    assert_shape(&batch, &["scenario_id", "position_id", "pnl"], 2);
    assert_eq!(text(&batch, "scenario_id"), ["up100", "up100"]);
    assert_eq!(text(&batch, "position_id"), ["POS_1", "POS_2"]);
    assert_eq!(opt_float(&batch, "pnl"), expected_pnl);

    let wide = ScenarioPnlBatchItem::concat([&item, &item]).expect("concat table");
    assert_shape(
        &wide,
        &[
            "scenario_id",
            "scenario_name",
            "total",
            "warning_count",
            "POS_1",
            "POS_2",
        ],
        2,
    );
    assert_eq!(text(&wide, "scenario_id"), ["up100", "up100"]);
    assert_eq!(
        data(&wide, "scenario_name"),
        &TableColumnData::NullableString(vec![
            Some("Rates +100 bp".to_owned()),
            Some("Rates +100 bp".to_owned()),
        ])
    );
    assert_eq!(
        opt_float(&wide, "total"),
        [Some(item.pnl.total.amount()), Some(item.pnl.total.amount())]
    );
    assert_eq!(
        data(&wide, "warning_count"),
        &TableColumnData::Int64(vec![0, 0])
    );
    assert_eq!(
        opt_float(&wide, "POS_1"),
        [expected_pnl[0], expected_pnl[0]]
    );
    assert_eq!(
        opt_float(&wide, "POS_2"),
        [expected_pnl[1], expected_pnl[1]]
    );

    // A clean batch has no warnings: the table keeps its columns and has no rows.
    let warnings = ScenarioPnlBatchItem::concat_warnings([&item]).expect("warnings table");
    assert_shape(&warnings, &["scenario_id", "kind", "target", "message"], 0);
}

#[test]
fn valuation_entity_table_lists_entity_subtotals() {
    let portfolio = deposit_portfolio();
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market_with_usd(),
        &FinstackConfig::default(),
        &Default::default(),
    )
    .expect("valuation");
    let table = valuation.to_entity_table().expect("entity table");
    assert_shape(&table, &["entity_id", "value", "currency"], 1);
    assert_eq!(text(&table, "entity_id"), ["ENTITY_A"]);
    assert_eq!(
        opt_float(&table, "value"),
        [Some(valuation.by_entity["ENTITY_A"].amount())]
    );
    assert_eq!(text(&table, "currency"), ["USD"]);
}

fn replay_timeline(rates_bp: &[f64]) -> ReplayTimeline {
    let start = base_date();
    ReplayTimeline::new(
        rates_bp
            .iter()
            .enumerate()
            .map(|(day, &bp)| {
                let date = start + Duration::days(i64::try_from(day).expect("day"));
                (date, usd_market_at_rate(date, bp))
            })
            .collect(),
    )
    .expect("timeline")
}

#[test]
fn replay_table_reports_values_and_mtm_pnl_by_date() {
    let portfolio = deposit_portfolio();
    let config = ReplayConfig {
        mode: ReplayMode::PvAndPnl,
        attribution_method: Default::default(),
        valuation_options: Default::default(),
        on_error: Default::default(),
    };
    let result = replay_portfolio(
        &portfolio,
        &replay_timeline(&[0.0, 50.0, 100.0]),
        &config,
        &FinstackConfig::default(),
    )
    .expect("replay");

    let table = result.to_table().expect("replay table");
    assert_shape(
        &table,
        &["date", "value", "daily_mtm_pnl", "cumulative_mtm_pnl"],
        3,
    );
    assert_eq!(
        text(&table, "date"),
        ["2024-01-01", "2024-01-02", "2024-01-03"]
    );
    assert_eq!(
        opt_float(&table, "value"),
        finite(
            result
                .steps
                .iter()
                .map(|s| s.valuation.total_base_currency.amount())
        )
    );
    let daily = opt_float(&table, "daily_mtm_pnl");
    let cumulative = opt_float(&table, "cumulative_mtm_pnl");
    assert_eq!(daily[0], None);
    assert_eq!(cumulative[0], None);
    assert_eq!(
        daily[1..],
        result.steps[1..]
            .iter()
            .map(|s| s.daily_mtm_pnl.map(|m| m.amount()))
            .collect::<Vec<_>>()
    );
    let last = cumulative[2].expect("cumulative pnl");
    assert!((last - result.summary.total_mtm_pnl.amount()).abs() < 1e-6);
}

#[test]
fn attribution_tables_export_factor_totals_positions_and_reconciliation() {
    let portfolio = deposit_portfolio();
    let config = ReplayConfig {
        mode: ReplayMode::FullAttribution,
        attribution_method: AttributionMethod::Parallel,
        valuation_options: Default::default(),
        on_error: Default::default(),
    };
    let result = replay_portfolio(
        &portfolio,
        &replay_timeline(&[450.0, 460.0]),
        &config,
        &FinstackConfig::default(),
    )
    .expect("replay");
    let attribution = result.steps[1].attribution.clone().expect("attribution");

    let table = attribution.to_table().expect("attribution table");
    let money_columns = [
        "total_pnl",
        "carry",
        "rates_curves_pnl",
        "credit_curves_pnl",
        "inflation_curves_pnl",
        "correlations_pnl",
        "fx_pnl",
        "fx_translation_pnl",
        "cross_factor_pnl",
        "vol_pnl",
        "model_params_pnl",
        "market_scalars_pnl",
        "residual",
    ];
    let mut columns = vec!["currency"];
    columns.extend(money_columns);
    columns.push("result_invalid");
    assert_shape(&table, &columns, 1);
    assert_eq!(text(&table, "currency"), ["USD"]);
    assert_eq!(
        opt_float(&table, "total_pnl"),
        [Some(attribution.total_pnl.amount())]
    );
    assert_eq!(
        opt_float(&table, "carry"),
        [Some(attribution.carry.amount())]
    );
    assert_eq!(
        opt_float(&table, "rates_curves_pnl"),
        [Some(attribution.rates_curves_pnl.amount())]
    );
    assert_eq!(
        opt_float(&table, "residual"),
        [Some(attribution.residual.amount())]
    );
    assert_eq!(
        opt_bool(&table, "result_invalid"),
        [Some(attribution.result_invalid)]
    );

    let by_step = result
        .to_attribution_table()
        .expect("replay attribution table");
    let mut step_columns = vec!["date"];
    step_columns.extend(columns.iter().copied());
    assert_shape(&by_step, &step_columns, 1);
    assert_eq!(text(&by_step, "date"), ["2024-01-02"]);
    assert_eq!(
        opt_float(&by_step, "total_pnl"),
        [Some(attribution.total_pnl.amount())]
    );
    assert_eq!(
        opt_float(&by_step, "carry"),
        [Some(attribution.carry.amount())]
    );

    let positions = attribution.to_position_table().expect("position table");
    assert_eq!(names(&positions)[0], "position_id");
    assert_eq!(positions.get_row_count(), 2);
    assert!(positions.get_columns().iter().all(|c| c.len() == 2));
    assert_eq!(text(&positions, "position_id"), ["POS_1", "POS_2"]);

    let reconciliation = attribution.reconciliation_check(1e-6);
    let table = reconciliation.to_table().expect("reconciliation table");
    assert_shape(&table, &["closure_error", "is_reconciled", "tolerance"], 1);
    assert_eq!(
        opt_float(&table, "closure_error"),
        finite([reconciliation.closure_error])
    );
    assert_eq!(
        opt_bool(&table, "is_reconciled"),
        [Some(reconciliation.is_reconciled)]
    );
    assert_eq!(opt_float(&table, "tolerance"), [Some(1e-6)]);
}

// ---------------------------------------------------------------------------
// Optimization
// ---------------------------------------------------------------------------

const TRADE_COLUMNS: [&str; 9] = [
    "position_id",
    "instrument_id",
    "trade_type",
    "current_quantity",
    "target_quantity",
    "delta_quantity",
    "direction",
    "current_weight",
    "target_weight",
];

#[test]
fn optimization_tables_export_trades_and_joined_weights() {
    let problem = PortfolioOptimizationProblem::new(
        deposit_portfolio(),
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::PvBase,
            filter: None,
        }),
    );
    let mut result =
        optimize(&problem, &market_with_usd(), &FinstackConfig::default()).expect("optimize");
    assert!(!result.trades.is_empty());

    let trades = result.to_trade_table().expect("trade table");
    assert_shape(&trades, &TRADE_COLUMNS, result.trades.len());
    assert_eq!(
        text(&trades, "position_id"),
        result
            .trades
            .iter()
            .map(|t| t.position_id.to_string())
            .collect::<Vec<_>>()
    );
    assert!(
        text(&trades, "trade_type")
            .iter()
            .all(|t| ["existing", "new_position", "close_out"].contains(&t.as_str()))
    );
    assert!(
        text(&trades, "direction")
            .iter()
            .all(|d| ["buy", "sell", "hold"].contains(&d.as_str()))
    );
    assert_eq!(
        opt_float(&trades, "target_weight"),
        finite(result.trades.iter().map(|t| t.target_weight))
    );

    let first = &result.trades[0];
    let single = first.to_table().expect("trade row");
    assert_shape(&single, &TRADE_COLUMNS, 1);
    assert_eq!(
        text(&single, "position_id"),
        [first.position_id.to_string()]
    );
    assert_eq!(
        text(&single, "instrument_id"),
        std::slice::from_ref(&first.instrument_id)
    );
    assert_eq!(
        opt_float(&single, "delta_quantity"),
        [Some(first.delta_quantity)]
    );
    assert_eq!(
        opt_float(&single, "current_quantity"),
        [Some(first.current_quantity)]
    );

    // A position present only in the optimal weights yields nulls elsewhere.
    result
        .optimal_weights
        .insert(PositionId::new("POS_NEW"), 0.0);
    let weights = result.to_weights_table().expect("weights table");
    assert_shape(
        &weights,
        &[
            "position_id",
            "current_weight",
            "optimal_weight",
            "weight_delta",
            "implied_quantity",
        ],
        3,
    );
    assert_eq!(text(&weights, "position_id"), ["POS_1", "POS_2", "POS_NEW"]);
    let optimal = opt_float(&weights, "optimal_weight");
    assert_eq!(optimal[0], result.optimal_weights.get("POS_1").copied());
    assert_eq!(optimal[2], Some(0.0));
    assert_eq!(opt_float(&weights, "current_weight")[2], None);
    assert_eq!(opt_float(&weights, "weight_delta")[2], None);
    let current_sum: f64 = opt_float(&weights, "current_weight")[..2]
        .iter()
        .map(|w| w.expect("current weight"))
        .sum();
    assert!((current_sum - 1.0).abs() < 1e-9);

    result.trades.clear();
    assert_shape(
        &result.to_trade_table().expect("empty trades"),
        &TRADE_COLUMNS,
        0,
    );
}

// ---------------------------------------------------------------------------
// Factor model reports
// ---------------------------------------------------------------------------

fn ois_curve(id: &str, as_of: Date) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of)
        .interp(InterpStyle::MonotoneConvex)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
        ])
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve")
}

fn bond(id: &str, currency: Currency, curve: &str) -> Bond {
    {
    let __issue = date!(2025 - 01 - 15);
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id((id).into())
            .notional(Money::new(1_000_000.0, currency).expect("money"))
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
            .discount_curve_id((curve).into())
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
    .expect("bond")
}

fn bond_position(pid: &str, bond: Bond, quantity: f64) -> Position {
    let iid = bond.id().to_owned();
    Position::new(
        pid,
        "ENTITY_A",
        iid,
        Arc::new(bond),
        quantity,
        PositionUnit::Units,
    )
    .expect("position")
}

fn rates_factor() -> FactorDefinition {
    FactorDefinition {
        id: FactorId::new("usd-rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: finstack_quant_core::market_data::bumps::BumpUnits::RateBp,
        },
        description: None,
    }
}

fn rates_model() -> FactorModel {
    let factor = rates_factor();
    FactorModel::from_config(FactorModelConfig {
        covariance: FactorCovarianceMatrix::new(vec![factor.id.clone()], vec![0.0001])
            .expect("covariance"),
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                id: Some("USD-OIS".to_owned()),
                ..Default::default()
            },
            attribute_filter: Default::default(),
            factor_id: factor.id.clone(),
        }]),
        factors: vec![factor],
        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(crate::common::one_unit_bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .expect("factor model")
}

fn bond_book(positions: Vec<Position>) -> Portfolio {
    positions
        .into_iter()
        .fold(
            Portfolio::builder("BONDS")
                .base_currency(Currency::USD)
                .as_of(date!(2025 - 01 - 15))
                .entity(Entity::new("ENTITY_A")),
            |builder, position| builder.position(position),
        )
        .build()
        .expect("portfolio")
}

#[test]
fn factor_what_if_and_stress_tables_follow_report_order() {
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(ois_curve("USD-OIS", as_of))
        .expect("market");
    let portfolio = bond_book(vec![
        bond_position("pos-a", bond("BOND-A", Currency::USD, "USD-OIS"), 1.0),
        bond_position("pos-b", bond("BOND-B", Currency::USD, "USD-OIS"), 2.0),
    ]);
    let model = rates_model();

    let what_if = model
        .position_what_if(
            &portfolio,
            &market,
            as_of,
            &[PositionChange::Resize {
                position_id: PositionId::new("pos-b"),
                new_quantity: 4.0,
            }],
        )
        .expect("what-if");
    let table = what_if.to_table().expect("what-if table");
    assert_shape(
        &table,
        &["factor_id", "absolute_change", "relative_change"],
        what_if.delta.len(),
    );
    assert_eq!(text(&table, "factor_id"), ["usd-rates"]);
    assert_eq!(
        float(&table, "absolute_change"),
        [what_if.delta[0].absolute_change]
    );
    assert_eq!(
        opt_float(&table, "relative_change"),
        [what_if.delta[0].relative_change]
    );
    assert!(what_if.delta[0].absolute_change > 0.0, "upsizing adds risk");
    // Independent 62-digit Hagan-West worksheet described below gives
    // a 1 bp central secant of -503.54059387298587 USD. Three lots
    // increasing to five at .0001 bp² add 405.6850074847349 USD².
    assert!((what_if.delta[0].absolute_change - 405.6850074847349).abs() < 1e-8);
    assert_eq!(what_if.delta[0].relative_change, Some(0.));

    let stress = model
        .factor_stress_pnl(
            &portfolio,
            &market,
            as_of,
            &[(FactorId::new("usd-rates"), 10.0)],
        )
        .expect("stress");
    let table = stress.to_table().expect("stress table");
    assert_shape(&table, &["position_id", "pnl"], 2);
    assert_eq!(text(&table, "position_id"), ["pos-a", "pos-b"]);
    let pnl = float(&table, "pnl");
    assert_eq!(
        pnl,
        stress
            .position_pnl
            .iter()
            .map(|(_, p)| *p)
            .collect::<Vec<_>>()
    );
    assert!(pnl[0] < 0.0, "rates up loses on a long bond");
    // Same +10 bp shock, two lots on the second line. Preserve the
    // original relative allowance and independently check each amount.
    assert!((pnl[0] + 5023.3181663092255).abs() < 1e-8);
    assert!((pnl[1] + 10046.636332618451).abs() < 1e-8);
    assert!((pnl[1] + 10046.636332618451).abs() < 1e-6 * pnl[0].abs());
}

#[test]
fn factor_assignment_tables_split_matched_and_unmatched_dependencies() {
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(ois_curve("USD-OIS", as_of))
        .expect("usd")
        .insert(ois_curve("EUR-OIS", as_of))
        .expect("eur");
    let portfolio = bond_book(vec![
        bond_position("usd-pos", bond("BOND-USD", Currency::USD, "USD-OIS"), 1.0),
        bond_position("eur-pos", bond("BOND-EUR", Currency::EUR, "EUR-OIS"), 1.0),
    ]);
    let mut report = rates_model()
        .assign_factors(&portfolio, &market)
        .expect("assignment");

    let matched: usize = report.assignments.iter().map(|a| a.mappings.len()).sum();
    assert!(matched > 0);
    assert_eq!(matched, 1);
    let table = report.to_table().expect("assignment table");
    assert_shape(
        &table,
        &["position_id", "factor_id", "beta", "dependency_json"],
        matched,
    );
    assert!(text(&table, "position_id").iter().all(|id| id == "usd-pos"));
    assert!(text(&table, "factor_id").iter().all(|id| id == "usd-rates"));
    let expected_betas: Vec<f64> = report
        .assignments
        .iter()
        .flat_map(|a| a.mappings.iter().map(|(_, _, beta)| *beta))
        .collect();
    assert_eq!(float(&table, "beta"), expected_betas);
    assert_eq!(text(&table, "position_id"), ["usd-pos"]);
    assert_eq!(text(&table, "factor_id"), ["usd-rates"]);
    assert_eq!(float(&table, "beta"), [1.0]);
    for dependency in text(&table, "dependency_json") {
        let value: serde_json::Value = serde_json::from_str(&dependency).expect("json");
        assert!(value.to_string().contains("USD-OIS"), "{value}");
    }

    let unmatched = report.to_unmatched_table().expect("unmatched table");
    assert_shape(
        &unmatched,
        &["position_id", "dependency_json"],
        report.unmatched.len(),
    );
    assert!(!report.unmatched.is_empty());
    assert_eq!(text(&unmatched, "position_id"), ["eur-pos"]);
    let dependency: serde_json::Value =
        serde_json::from_str(&text(&unmatched, "dependency_json")[0]).expect("EUR dependency");
    assert_eq!(
        dependency,
        serde_json::json!({"curve":{"id":"EUR-OIS","curve_type":"discount"}})
    );
    assert!(
        text(&unmatched, "position_id")
            .iter()
            .all(|id| id == "eur-pos")
    );
    assert!(
        text(&unmatched, "dependency_json")
            .iter()
            .any(|d| d.contains("EUR-OIS"))
    );

    report.assignments[0].mappings[0].2 = 0.8;
    assert!(report.to_table().is_err());
    assert!(report.to_unmatched_table().is_err());
}

#[test]
fn factor_pnl_profile_table_has_one_column_per_position() {
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(ois_curve("USD-OIS", as_of))
        .expect("market");
    let bond_a = bond("BOND-A", Currency::USD, "USD-OIS");
    let bond_b = bond("BOND-B", Currency::USD, "USD-OIS");
    let portfolio = Portfolio::builder("profile-table")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("e"))
        .position(
            Position::new(
                "pos-a",
                "e",
                "BOND-A",
                Arc::new(bond_a),
                1.0,
                PositionUnit::Units,
            )
            .expect("pos-a"),
        )
        .position(
            Position::new(
                "pos-b",
                "e",
                "BOND-B",
                Arc::new(bond_b),
                3.0,
                PositionUnit::Units,
            )
            .expect("pos-b"),
        )
        .build()
        .expect("portfolio");
    let bump_config = BumpSizeConfig {
        rates_bp: Some(25.0),
        ..BumpSizeConfig::default()
    };
    let profile = compute_pnl_profiles(
        &portfolio,
        &[rates_factor()],
        &market,
        as_of,
        Some(bump_config),
        Some(5),
    )
    .expect("profiles")
    .remove(0);

    let table = profile.to_table().expect("profile table");
    assert_shape(&table, &["shift", "move", "pos-a", "pos-b"], 5);
    assert_eq!(float(&table, "shift"), profile.shifts);
    // A 25 bp rates bump on a five-point grid moves the curve -50..+50 bp.
    assert_eq!(profile.bump_size, 25.0);
    assert_eq!(profile.bump_units, BumpUnits::RateBp);
    assert_eq!(float(&table, "move"), [-50.0, -25.0, 0.0, 25.0, 50.0]);
    let a = float(&table, "pos-a");
    let b = float(&table, "pos-b");
    assert_eq!(
        a,
        profile
            .position_pnls
            .iter()
            .map(|row| row[0])
            .collect::<Vec<_>>()
    );
    // Independent Decimal (62 digits). USNY semiannual USD 25,000 and
    // USD 1m principal on days 181,365,546,730,911,1098,1279,1462,1643,1826.
    // Integrate Hagan-West forwards on ACT/365F (day 546 precedes the
    // Region II knee, remaining off-node dates use Region I). Base PV
    // 1,114,745.085403956. Apply constant zero-rate shifts of ±25/50 bp.
    // Each line allows 1e-8 USD for subtraction of seven-digit endpoints.
    assert_eq!(profile.shifts, [-2., -1., 0., 1., 2.]);
    assert_eq!(
        profile.coordinate,
        finstack_quant_factor::FactorCoordinate::RatesBp
    );
    let controls = [
        (25482.200985703847, 76446.60295711154),
        (12664.495356050767, 37993.4860681523),
        (0., 0.),
        (-12513.151721816625, -37539.45516544987),
        (-24876.803525442367, -74630.4105763271),
    ];
    for ((pa, pb), (unit, triple)) in a.iter().zip(b).zip(controls) {
        assert!((*pa - unit).abs() < 1e-8, "{pa} vs {unit}");
        assert!((pb - triple).abs() < 1e-8, "{pb} vs {triple}");
        assert!((pb - triple).abs() <= 1e-6 * pa.abs().max(1.0));
    }

    let invalid = FactorPnlProfile {
        position_ids: vec!["pos-a".to_owned(), "pos-a".to_owned()],
        ..profile.clone()
    };
    assert!(invalid.to_table().is_err(), "duplicate positions");
    let mismatched = FactorPnlProfile {
        shifts: vec![0.0],
        ..profile
    };
    assert!(mismatched.to_table().is_err(), "axis length mismatch");
}

#[test]
fn credit_vol_tables_export_levels_and_optional_positions() {
    use finstack_quant_factor::credit::hierarchy::CreditFactorModel;
    use finstack_quant_factor::risk::{
        ResidualAllocation, ResidualContributionSource, ResidualOverlay, ResidualSource,
        apply_residual_contributions, decompose_factors,
    };
    use finstack_quant_factor::{FactorBasis, FactorCoordinate, SensitivityMatrix};

    let model: CreditFactorModel = serde_json::from_value(json!({
        "schema":"finstack_quant.credit_factor_model/1", "source":"supplied",
        "as_of":"2024-03-29", "calibration_window":{"start":"2022-03-29","end":"2024-03-29"},
        "policy":"globally_off", "generic_factor":{"name":"CDX IG","series_id":"cdx.ig.5y"},
        "hierarchy":{"levels":["sector","rating"]}, "panel_frequency":"monthly",
        "use_returns_or_levels":"returns", "bucket_weighting":"equal",
        "config":{"risk_measure":"volatility","horizon_years":1.,"factors":[],
            "covariance":{"n":0,"factor_ids":[],"data":[]},"matching":{"mapping_table":[]}},
        "issuer_betas":[], "anchor_state":{"pc":0.,"by_level":[]},
        "static_correlation":{"factor_ids":[],"data":[]},
        "vol_state":{"factors":{},"idiosyncratic":{}}, "factor_histories":null,
        "diagnostics":{"mode_counts":{},"bucket_sizes_per_level":[],"fold_ups":[],
            "r_squared_histogram":null,"tag_taxonomy":{}}
    }))
    .expect("supplied credit hierarchy");
    let ids = vec![
        FactorId::new("credit::generic"),
        FactorId::new("credit::level0::Sector::Energy"),
        FactorId::new("credit::level1::Sector.Rating::Energy.IG"),
    ];
    let sensitivity =
        SensitivityMatrix::from_rows(vec!["ACME-5Y".into()], ids.clone(), vec![vec![2., 2., 2.]])
            .expect("credit holding");
    let basis = FactorBasis {
        reporting_currency: Currency::USD,
        horizon_years: 1.,
        covariance_units: vec![FactorCoordinate::CreditBp; 3],
        sensitivity_units: vec![FactorCoordinate::CreditBp; 3],
    };
    let report_for = |data, variance, by_position| {
        let covariance =
            FactorCovarianceMatrix::new(ids.clone(), data).expect("diagonal covariance");
        let mut risk =
            decompose_factors(&sensitivity, &covariance, &RiskMeasure::Volatility, &basis)
                .expect("factor risk");
        apply_residual_contributions(
            &mut risk,
            ResidualOverlay {
                reporting_currency: Currency::USD,
                horizon_years: 1.,
                zero_cross_covariance: true,
                sources: vec![ResidualSource {
                    source: ResidualContributionSource::Other,
                    variance,
                }],
                allocations: vec![ResidualAllocation {
                    position_id: "ACME-5Y".into(),
                    source: ResidualContributionSource::Other,
                    residual_variance: variance,
                }],
            },
        )
        .expect("issuer residual");
        build_credit_vol_report(&risk, &model, by_position).expect("credit report")
    };
    // At two USD per bp the three independent variance components are
    // .001, .0005, .00075. Adding .00025 gives sigma=.05 and level
    // contributions .01 and .015.
    let report = report_for(
        vec![0.00025, 0., 0., 0., 0.000125, 0., 0., 0., 0.0001875],
        0.00025,
        false,
    );
    assert_eq!(report.total, 0.05);
    assert_eq!(report.generic, 0.02);
    assert_eq!(report.idiosyncratic_total, 0.005);

    let levels = report.to_level_table().expect("level table");
    assert_shape(&levels, &["level_name", "total"], 2);
    assert_eq!(text(&levels, "level_name"), ["sector", "rating"]);
    assert_eq!(float(&levels, "total"), [0.01, 0.015]);

    let position_columns = ["position_id", "factor_total", "idiosyncratic", "total"];
    assert_shape(
        &report.to_position_table().expect("empty positions"),
        &position_columns,
        0,
    );

    // Separate one-position example. Systematic variance .00102 and
    // residual variance .000136 give sigma=.034, allocated .03 and .004.
    let report = report_for(
        vec![0.00017, 0., 0., 0., 0.000085, 0., 0., 0., 0.],
        0.000136,
        true,
    );
    let positions = report.to_position_table().expect("position table");
    assert_shape(&positions, &position_columns, 1);
    assert_eq!(text(&positions, "position_id"), ["ACME-5Y"]);
    assert_eq!(float(&positions, "factor_total"), [0.03]);
    assert_eq!(float(&positions, "idiosyncratic"), [0.004]);
    assert_eq!(float(&positions, "total"), [0.034]);
}

// ---------------------------------------------------------------------------
// Return attribution analytics
// ---------------------------------------------------------------------------

const BRINSON_COLUMNS: [&str; 5] = ["sector", "allocation", "selection", "interaction", "total"];

fn brinson_basis() -> ReportingBasis {
    ReportingBasis {
        portfolio_series_id: "PORT".to_owned(),
        benchmark_series_id: "BENCH".to_owned(),
        return_policy: "total_return".to_owned(),
        valuation: "eod".to_owned(),
        fx: "USD".to_owned(),
        fees: "gross".to_owned(),
    }
}

fn brinson_period(tilt: f64) -> Vec<SectorPeriod> {
    vec![
        SectorPeriod {
            sector: "GOVT".to_owned(),
            portfolio_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                4, 1,
            )),
            benchmark_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                5, 1,
            )),
            portfolio_return: Some(0.010 + tilt),
            benchmark_return: Some(0.008),
        },
        SectorPeriod {
            sector: "CORP".to_owned(),
            portfolio_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                6, 1,
            )),
            benchmark_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                5, 1,
            )),
            portfolio_return: Some(0.020),
            benchmark_return: Some(0.015 + tilt),
        },
    ]
}

fn assert_sector_table(table: &TableEnvelope, rows: &[SectorEffect]) {
    assert_shape(table, &BRINSON_COLUMNS, rows.len());
    assert_eq!(
        text(table, "sector"),
        rows.iter().map(|r| r.sector.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(table, "allocation"),
        finite(rows.iter().map(|r| r.allocation))
    );
    assert_eq!(
        opt_float(table, "selection"),
        finite(rows.iter().map(|r| r.selection))
    );
    assert_eq!(
        opt_float(table, "interaction"),
        finite(rows.iter().map(|r| r.interaction))
    );
    assert_eq!(
        opt_float(table, "total"),
        finite(rows.iter().map(|r| r.total))
    );
}

#[test]
fn brinson_tables_export_period_and_linked_sector_effects() {
    let c1 = AttributionPeriodConfig {
        start: date!(2025 - 01 - 01),
        end: date!(2025 - 04 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let c2 = AttributionPeriodConfig {
        start: date!(2025 - 04 - 01),
        end: date!(2025 - 07 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let first = brinson_fachler(&brinson_period(0.0), &c1).expect("period 1");
    let second = brinson_fachler(&brinson_period(0.002), &c2).expect("period 2");
    let table = first.to_table().expect("period table");
    assert_sector_table(&table, &first.sectors);
    assert_eq!(text(&table, "sector"), ["GOVT", "CORP"]);
    let allocation_sum: f64 = opt_float(&table, "allocation")
        .iter()
        .map(|v| v.expect("allocation"))
        .sum();
    assert!((allocation_sum - first.total_allocation).abs() < 1e-12);

    let linked = carino_link(&[first, second]).expect("linked");
    assert_sector_table(
        &linked.to_table().expect("linked table"),
        &linked.linked_sectors,
    );

    // Non-finite effects occupy null slots.
    let degenerate = BrinsonPeriodResult {
        sectors: vec![SectorEffect {
            sector: "NAN".to_owned(),
            allocation: f64::NAN,
            selection: 0.001,
            interaction: f64::INFINITY,
            total: 0.0,
        }],
        ..linked.periods[0].clone()
    };
    let table = degenerate.to_table().expect("degenerate table");
    assert_eq!(opt_float(&table, "allocation"), [None]);
    assert_eq!(opt_float(&table, "selection"), [Some(0.001)]);
    assert_eq!(opt_float(&table, "interaction"), [None]);
}

#[test]
fn factor_brinson_tables_export_factor_and_asset_contributions() {
    let input = FactorBrinsonInput {
        asset_ids: vec!["A0".to_owned(), "A1".to_owned()],
        asset_returns: vec![0.012, 0.018],
        exposures: vec![1.0, 0.0, 0.0, 1.0],
        factor_names: vec!["VALUE".to_owned(), "MOMENTUM".to_owned()],
        portfolio_weights: vec![
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(7, 1)),
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(3, 1)),
        ],
        benchmark_weights: vec![
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 1)),
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 1)),
        ],
    };
    let result = factor_brinson_attribution(&input, &[0.012, 0.018]).expect("factor brinson");

    let factors = result.to_table().expect("factor table");
    assert_shape(
        &factors,
        &["factor", "active_loading", "factor_return", "contribution"],
        2,
    );
    assert_eq!(text(&factors, "factor"), ["VALUE", "MOMENTUM"]);
    let loadings = opt_float(&factors, "active_loading");
    assert!((loadings[0].expect("loading") - 0.2).abs() < 1e-12);
    assert!((loadings[1].expect("loading") + 0.2).abs() < 1e-12);
    assert_eq!(
        opt_float(&factors, "factor_return"),
        [Some(0.012), Some(0.018)]
    );
    assert_eq!(
        opt_float(&factors, "contribution"),
        finite(result.factor_contributions.iter().map(|r| r.contribution))
    );

    let assets = result.to_asset_contributions_table().expect("asset table");
    assert_shape(
        &assets,
        &["asset", "specific_return", "active_weight", "contribution"],
        2,
    );
    assert_eq!(text(&assets, "asset"), ["A0", "A1"]);
    assert_eq!(
        opt_float(&assets, "specific_return"),
        finite(result.asset_contributions.iter().map(|r| r.specific_return))
    );
    let active = opt_float(&assets, "active_weight");
    assert!((active[0].expect("weight") - 0.2).abs() < 1e-12);
    assert_eq!(
        opt_float(&assets, "contribution"),
        finite(result.asset_contributions.iter().map(|r| r.contribution))
    );
}

fn campisi_side(weights: [&str; 2], tilt: f64) -> Vec<FiPositionSnapshot> {
    let leg = |basis: &str, duration, opening, closing| FiQuoteLeg {
        sensitivity_basis: basis.to_owned(),
        duration,
        opening: FiQuote {
            basis: basis.to_owned(),
            rate: opening,
        },
        closing: FiQuote {
            basis: basis.to_owned(),
            rate: closing,
        },
    };
    weights
        .iter()
        .enumerate()
        .map(|(index, weight)| FiPositionSnapshot {
            id: format!("P{index}"),
            sector: format!("S{index}"),
            weight: serde_json::from_value::<DecimalWire>(json!(weight)).expect("weight"),
            total_return: 0.012 + tilt * (index as f64 + 1.0),
            opening_market_value: Money::new(100.0, Currency::USD).expect("money"),
            annual_coupon: Money::new(4.0, Currency::USD).expect("money"),
            treasury: Some(leg("UST 5Y par", 5.0, 0.03, 0.029)),
            spread: Some(leg("USD-OIS settlement Z", 4.0, 0.01, 0.0105)),
        })
        .collect()
}

fn campisi_config(start: Date, end: Date) -> FiAttributionConfig {
    FiAttributionConfig {
        start,
        end,
        currency: Currency::USD,
        basis: ReportingBasis {
            portfolio_series_id: "portfolio".into(),
            benchmark_series_id: "benchmark".into(),
            return_policy: "reinvested".into(),
            valuation: "dirty settlement".into(),
            fx: "native USD".into(),
            fees: "net of fees".into(),
        },
        sectors: vec!["S0".to_owned(), "S1".to_owned()],
    }
}

#[test]
fn campisi_tables_export_period_and_linked_sector_effects() {
    let campisi = |start, end| {
        campisi_attribution(
            &campisi_side(["0.6", "0.4"], 0.001),
            &campisi_side(["0.5", "0.5"], 0.0),
            &campisi_config(start, end),
        )
        .expect("campisi")
    };
    let period = campisi(date!(2025 - 01 - 01), date!(2025 - 04 - 01));
    let next = campisi(date!(2025 - 04 - 01), date!(2025 - 07 - 01));
    let table = period.to_table().expect("campisi table");
    assert_shape(
        &table,
        &[
            "sector",
            "portfolio_weight",
            "benchmark_weight",
            "portfolio_return",
            "benchmark_return",
            "benchmark_comparator",
            "allocation",
            "active_carry",
            "active_treasury",
            "active_spread",
            "residual",
            "total_active",
        ],
        2,
    );
    let sectors = &period.sectors;
    assert_eq!(text(&table, "sector"), ["S0", "S1"]);
    assert_eq!(
        opt_float(&table, "portfolio_weight"),
        [Some(0.6), Some(0.4)]
    );
    assert_eq!(
        opt_float(&table, "benchmark_weight"),
        [Some(0.5), Some(0.5)]
    );
    assert_eq!(
        opt_float(&table, "portfolio_return"),
        sectors
            .iter()
            .map(|s| s.portfolio_return)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(&table, "benchmark_return"),
        sectors
            .iter()
            .map(|s| s.benchmark_return)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(&table, "benchmark_comparator"),
        finite(sectors.iter().map(|s| s.benchmark_comparator))
    );
    assert_eq!(
        opt_float(&table, "allocation"),
        finite(sectors.iter().map(|s| s.allocation))
    );
    assert_eq!(
        opt_float(&table, "total_active"),
        finite(sectors.iter().map(|s| s.total_active))
    );

    let linked = campisi_carino_link(&[period, next]).expect("linked");
    let table = linked.to_table().expect("linked table");
    assert_shape(
        &table,
        &[
            "sector",
            "allocation",
            "active_carry",
            "active_treasury",
            "active_spread",
            "residual",
            "total_active",
        ],
        linked.linked_sectors.len(),
    );
    let rows = &linked.linked_sectors;
    assert_eq!(
        text(&table, "sector"),
        rows.iter().map(|r| r.sector.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(&table, "active_carry"),
        finite(rows.iter().map(|r| r.active_carry))
    );
    assert_eq!(
        opt_float(&table, "active_treasury"),
        finite(rows.iter().map(|r| r.active_treasury))
    );
    assert_eq!(
        opt_float(&table, "active_spread"),
        finite(rows.iter().map(|r| r.active_spread))
    );
    assert_eq!(
        opt_float(&table, "residual"),
        finite(rows.iter().map(|r| r.residual))
    );
}

#[test]
fn grid_tables_export_cells_sectors_and_linked_totals() {
    let position = |cell: &str, sector: &str, w_tenths: i64, total_return| GridPosition {
        cell: cell.to_owned(),
        sector: sector.to_owned(),
        weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(w_tenths, 1)),
        total_return,
    };
    let portfolio = vec![
        position("0-3", "GOVT", 3, 0.012),
        position("0-3", "CORP", 2, 0.020),
        position("3-7", "CORP", 5, 0.025),
    ];
    let benchmark = vec![
        position("0-3", "GOVT", 4, 0.010),
        position("3-7", "GOVT", 3, 0.015),
        position("3-7", "CORP", 3, 0.022),
    ];
    let c1 = AttributionPeriodConfig {
        start: date!(2025 - 01 - 01),
        end: date!(2025 - 04 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let c2 = AttributionPeriodConfig {
        start: date!(2025 - 04 - 01),
        end: date!(2025 - 07 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let result = grid_attribution(&portfolio, &benchmark, &c1).expect("grid");
    let result2 = grid_attribution(&portfolio, &benchmark, &c2).expect("grid 2");

    let cells = result.to_table().expect("cell table");
    assert_shape(
        &cells,
        &[
            "cell",
            "portfolio_weight",
            "benchmark_weight",
            "benchmark_cell_return",
            "curve_effect",
        ],
        2,
    );
    assert_eq!(text(&cells, "cell"), ["0-3", "3-7"]);
    let pw = opt_float(&cells, "portfolio_weight");
    assert!((pw[0].expect("weight") - 0.5).abs() < 1e-12);
    assert!((pw[1].expect("weight") - 0.5).abs() < 1e-12);
    let bw = opt_float(&cells, "benchmark_weight");
    assert!((bw[0].expect("weight") - 0.4).abs() < 1e-12);
    assert!((bw[1].expect("weight") - 0.6).abs() < 1e-12);
    let curve_sum: f64 = opt_float(&cells, "curve_effect")
        .iter()
        .map(|v| v.expect("curve effect"))
        .sum();
    assert!((curve_sum - result.total_curve).abs() < 1e-12);

    let sectors = result.to_sector_effects_table().expect("sector table");
    assert_shape(
        &sectors,
        &["cell", "sector", "allocation_effect", "selection_effect"],
        result.sector_effects.len(),
    );
    assert_eq!(
        text(&sectors, "sector"),
        result
            .sector_effects
            .iter()
            .map(|r| r.sector.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        opt_float(&sectors, "selection_effect"),
        finite(result.sector_effects.iter().map(|r| r.selection_effect))
    );

    let linked = grid_carino_link(&[result, result2]).expect("linked");
    let table = linked.to_table().expect("linked table");
    assert_shape(
        &table,
        &[
            "portfolio_return_compounded",
            "benchmark_return_compounded",
            "active_return_compounded",
            "linked_curve",
            "linked_sector",
            "linked_selection",
        ],
        1,
    );
    assert_eq!(
        opt_float(&table, "portfolio_return_compounded"),
        [Some(linked.portfolio_return_compounded)]
    );
    assert_eq!(
        opt_float(&table, "linked_curve"),
        [Some(linked.linked_curve)]
    );
    assert_eq!(
        opt_float(&table, "linked_selection"),
        [Some(linked.linked_selection)]
    );
}

#[test]
fn excess_return_tables_export_cells_and_positions() {
    let reference = [
        ReferenceReturn {
            duration: 0.25,
            total_return: 0.01,
        },
        ReferenceReturn {
            duration: 2.25,
            total_return: 0.05,
        },
    ];
    let cells =
        cell_returns_from_reference(&reference, "UST", &CellConfig { width: 0.5 }).expect("cells");
    let table = cells.to_table().expect("cell table");
    assert_shape(
        &table,
        &["label", "lower", "upper", "base_return", "observed"],
        5,
    );
    assert_eq!(
        opt_float(&table, "lower"),
        some_all([0.0, 0.5, 1.0, 1.5, 2.0])
    );
    assert_eq!(
        opt_float(&table, "upper"),
        some_all([0.5, 1.0, 1.5, 2.0, 2.5])
    );
    assert_eq!(
        text(&table, "label"),
        cells
            .cells
            .iter()
            .map(|c| c.label.clone())
            .collect::<Vec<_>>()
    );
    // Only the two reference cells are observed; the gaps are filled.
    assert_eq!(
        opt_bool(&table, "observed"),
        some_all([true, false, false, false, true])
    );
    assert_eq!(opt_float(&table, "base_return")[0], Some(0.01));

    let positions = [
        ExcessReturnPosition {
            id: "Bond1".to_owned(),
            weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 1)),
            duration: 0.4,
            total_return: 0.02,
        },
        ExcessReturnPosition {
            id: "Bond2".to_owned(),
            weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 1)),
            duration: 2.4,
            total_return: 0.07,
        },
    ];
    let result = excess_returns(&positions, &cells).expect("excess");
    let table = result.to_table().expect("excess table");
    assert_shape(&table, &["id", "cell", "base_return", "excess_return"], 2);
    assert_eq!(text(&table, "id"), ["Bond1", "Bond2"]);
    assert_eq!(
        text(&table, "cell"),
        [cells.cells[0].label.clone(), cells.cells[4].label.clone()]
    );
    let excess = opt_float(&table, "excess_return");
    assert!((excess[0].expect("excess") - 0.01).abs() < 1e-12);
    assert!((excess[1].expect("excess") - 0.02).abs() < 1e-12);
}

#[test]
fn linked_return_table_reports_one_summary_row() {
    let long_grid = [
        date!(2023 - 01 - 01),
        date!(2023 - 09 - 01),
        date!(2024 - 05 - 01),
        date!(2025 - 01 - 01),
    ];
    let linked = twrr_linked(&[0.01, 0.02, -0.005], &long_grid).expect("linked");
    let table = linked.to_table().expect("linked table");
    assert_shape(
        &table,
        &[
            "start",
            "end",
            "cumulative",
            "annualised",
            "is_annualised",
            "terminal_loss",
            "num_periods",
        ],
        1,
    );
    // Decimal gross product and 731-day ACT/365F annualization.
    let expected = 0.025049;
    assert!((opt_float(&table, "cumulative")[0].expect("cumulative") - expected).abs() < 1e-12);
    assert!(
        (opt_float(&table, "annualised")[0].expect("annualised") - 0.012429902854729143).abs()
            < 1e-12
    );
    assert_eq!(opt_bool(&table, "is_annualised"), [Some(true)]);
    assert_eq!(opt_bool(&table, "terminal_loss"), [Some(false)]);
    assert_eq!(opt_int(&table, "num_periods"), [Some(3)]);

    let short =
        twrr_linked(&[0.01], &[date!(2023 - 03 - 01), date!(2024 - 02 - 29)]).expect("short");
    let table = short.to_table().expect("short table");
    assert_eq!(opt_bool(&table, "is_annualised"), [Some(false)]);
    assert_eq!(opt_float(&table, "annualised"), [None]);
}

#[test]
fn weight_allocation_table_exports_strategy_rows() {
    let spec: WeightAllocationSpec = serde_json::from_value(json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "low_vol", "returns": [0.01, 0.02, 0.01, 0.02]},
            {"id": "high_vol", "returns": [0.05, -0.05, 0.05, -0.05]}
        ],
        "sample": {
            "dates": ["2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04", "2025-01-05"],
            "return_basis": "daily_simple_total_return",
            "sampling": "daily",
            "fees": "net",
            "flows": "external flows removed",
            "cutoff": "2025-01-05",
            "currency": "USD"
        }
    }))
    .expect("spec");
    let result = allocate_weights(&spec).expect("allocation");

    let table = result.to_table().expect("allocation table");
    assert_shape(
        &table,
        &["id", "weight", "capital", "volatility", "risk_contribution"],
        2,
    );
    assert_eq!(text(&table, "id"), ["low_vol", "high_vol"]);
    let weights = opt_float(&table, "weight");
    let low = weights[0].expect("weight");
    let high = weights[1].expect("weight");
    // The sample volatilities have ratio 1:10, implying exact shares 10/11, 1/11.
    assert!((low - 0.9090909090909091).abs() < 1e-12);
    assert!((high - 0.09090909090909091).abs() < 1e-12);
    assert_eq!(opt_float(&table, "capital"), [Some(909.09), Some(90.91)]);
    let sd = opt_float(&table, "volatility");
    assert!((sd[0].expect("low") - 0.005773502691896258).abs() < 1e-16);
    assert!((sd[1].expect("high") - 0.05773502691896258).abs() < 1e-16);
    assert_eq!(opt_float(&table, "risk_contribution"), [None, None]);
}

// ---------------------------------------------------------------------------
// Metrics, margin, and materialization
// ---------------------------------------------------------------------------

#[test]
fn bucketed_metric_table_decodes_components_and_entity_totals() {
    let mut aggregated = IndexMap::new();
    for (key, total, by_entity) in [
        (
            "bucketed_dv01::USD-OIS::2y",
            -10.0,
            vec![("E1", -4.0), ("E2", -6.0)],
        ),
        ("bucketed_cs01::ACME::5y", 3.0, vec![("E1", 3.0)]),
        ("bucketed_dv01::USD-OIS::10y", -20.0, vec![("E2", -20.0)]),
    ] {
        aggregated.insert(
            MetricId::custom(key),
            AggregatedMetric {
                metric_id: key.to_owned(),
                basis: finstack_quant_valuations::metrics::MetricBasis::new(
                    finstack_quant_valuations::metrics::MetricAggregation::NativeMoney,
                    finstack_quant_valuations::metrics::ShockBasis::DirectRate,
                ),
                currency: Some(Currency::USD),
                theta_period_days: None,
                missing_positions: vec![],
                total,
                by_entity: by_entity
                    .into_iter()
                    .map(|(entity, value)| (EntityId::new(entity), value))
                    .collect(),
            },
        );
    }
    let metrics = PortfolioMetrics {
        aggregated,
        ..Default::default()
    };

    let table = metrics
        .to_bucketed_table_long(&MetricId::BucketedDv01)
        .expect("bucketed table");
    assert_shape(
        &table,
        &[
            "component_1",
            "component_2",
            "total",
            "by_entity",
            "aggregation",
            "shock",
            "currency",
            "theta_period_days",
            "missing_positions",
            "complete",
        ],
        2,
    );
    assert_eq!(text(&table, "component_1"), ["USD-OIS", "USD-OIS"]);
    assert_eq!(text(&table, "component_2"), ["2y", "10y"]);
    assert_eq!(text(&table, "shock"), ["direct_rate", "direct_rate"]);
    assert_eq!(opt_float(&table, "total"), [Some(-10.0), Some(-20.0)]);
    let by_entity: Vec<serde_json::Value> = text(&table, "by_entity")
        .iter()
        .map(|c| serde_json::from_str(c).expect("json"))
        .collect();
    assert_eq!(
        by_entity,
        [json!({"E1": -4.0, "E2": -6.0}), json!({"E2": -20.0})]
    );

    // The ladder pivots tenors into columns, shortest first, whatever the
    // order the buckets were aggregated in.
    let wide = metrics
        .to_bucketed_table_wide(&MetricId::BucketedDv01)
        .expect("ladder");
    assert_shape(&wide, &["component_1", "shock", "2y", "10y"], 1);
    assert_eq!(text(&wide, "component_1"), ["USD-OIS"]);
    assert_eq!(opt_float(&wide, "2y"), [Some(-10.0)]);
    assert_eq!(opt_float(&wide, "10y"), [Some(-20.0)]);
    let mut reordered = metrics.clone();
    reordered.aggregated.reverse();
    let wide = reordered
        .to_bucketed_table_wide(&MetricId::BucketedDv01)
        .expect("reordered ladder");
    assert_shape(&wide, &["component_1", "shock", "2y", "10y"], 1);

    let none = metrics
        .to_bucketed_table_long(&MetricId::custom("bucketed_vega"))
        .expect("unmatched base");
    assert_shape(
        &none,
        &[
            "component_1",
            "total",
            "by_entity",
            "aggregation",
            "shock",
            "currency",
            "theta_period_days",
            "missing_positions",
            "complete",
        ],
        0,
    );
}

fn netting_set(
    id: NettingSetId,
    csa_id: Option<&str>,
    initial: f64,
    methodology: ImMethodology,
    breakdown: &[(&str, f64)],
) -> NettingSetMargin {
    let usd = |amount| Money::new(amount, Currency::USD).expect("money");
    let mut margin = NettingSetMargin {
        netting_set_id: id,
        csa_id: csa_id.map(str::to_owned),
        as_of: base_date(),
        initial_margin: usd(initial),
        variation_margin: usd(initial / 10.0),
        total_margin: usd(initial * 1.1),
        position_count: 3,
        im_methodology: methodology,
        is_approximate: false,
        sensitivities: None,
        im_breakdown: Default::default(),
        degraded_position_ids: Vec::new(),
    };
    for (risk_class, amount) in breakdown {
        margin
            .im_breakdown
            .insert((*risk_class).to_owned(), usd(*amount));
    }
    margin
}

#[test]
fn margin_tables_sort_risk_classes_and_netting_sets() {
    let bilateral = netting_set(
        NettingSetId::bilateral("CP_B", "CSA_1"),
        Some("CSA_1"),
        1_000.0,
        ImMethodology::Simm,
        &[("rates", 700.0), ("credit", 200.0), ("fx", 100.0)],
    );
    let table = bilateral.to_table().expect("netting set table");
    assert_shape(
        &table,
        &["netting_set_id", "risk_class", "initial_margin", "currency"],
        3,
    );
    let id = bilateral.netting_set_id.to_string();
    assert_eq!(text(&table, "netting_set_id"), [id.clone(), id.clone(), id]);
    assert_eq!(text(&table, "risk_class"), ["credit", "fx", "rates"]);
    assert_eq!(
        opt_float(&table, "initial_margin"),
        [Some(200.0), Some(100.0), Some(700.0)]
    );
    assert!(text(&table, "currency").iter().all(|c| c == "USD"));

    let cleared = netting_set(
        NettingSetId::cleared("LCH"),
        None,
        500.0,
        ImMethodology::ClearingHouse,
        &[],
    );
    assert_shape(
        &cleared.to_table().expect("empty breakdown"),
        &["netting_set_id", "risk_class", "initial_margin", "currency"],
        0,
    );

    let usd = |amount| Money::new(amount, Currency::USD).expect("money");
    let mut result = PortfolioMarginResult {
        as_of: base_date(),
        base_currency: Currency::USD,
        total_initial_margin: usd(1_500.0),
        total_variation_margin: usd(150.0),
        total_margin: usd(1_650.0),
        by_csa: Default::default(),
        total_required_im_collateral: usd(0.0),
        total_im_transfer: usd(0.0),
        total_segregated_im: usd(0.0),
        by_netting_set: Default::default(),
        total_positions: 6,
        positions_without_margin: 0,
        degraded_positions: Vec::new(),
        notes: Vec::new(),
    };
    for margin in [bilateral.clone(), cleared.clone()] {
        result
            .by_netting_set
            .insert(margin.netting_set_id.clone(), margin);
    }

    let table = result.to_table().expect("margin table");
    assert_shape(
        &table,
        &[
            "netting_set_id",
            "csa_id",
            "is_cleared",
            "initial_margin",
            "variation_margin",
            "total_margin",
            "currency",
            "position_count",
            "im_methodology",
            "is_approximate",
            "is_partial",
        ],
        2,
    );
    let mut ordered = [bilateral, cleared];
    ordered.sort_by_key(|m| m.netting_set_id.to_string());
    assert_eq!(
        text(&table, "netting_set_id"),
        ordered
            .iter()
            .map(|m| m.netting_set_id.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        opt_text(&table, "csa_id"),
        ordered.iter().map(|m| m.csa_id.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        opt_bool(&table, "is_cleared"),
        some_all(ordered.iter().map(NettingSetMargin::is_cleared))
    );
    assert_eq!(
        opt_float(&table, "initial_margin"),
        some_all(ordered.iter().map(|m| m.initial_margin.amount()))
    );
    assert_eq!(
        opt_float(&table, "total_margin"),
        some_all(ordered.iter().map(|m| m.total_margin.amount()))
    );
    assert_eq!(opt_int(&table, "position_count"), [Some(3), Some(3)]);
    assert_eq!(
        text(&table, "im_methodology"),
        ordered
            .iter()
            .map(|m| m.im_methodology.to_string())
            .collect::<Vec<_>>()
    );
    assert!(text(&table, "im_methodology").contains(&"clearing_house".to_owned()));
    assert_eq!(
        opt_bool(&table, "is_approximate"),
        [Some(false), Some(false)]
    );
    assert_eq!(opt_bool(&table, "is_partial"), [Some(false), Some(false)]);

    let overflow_key = result
        .by_netting_set
        .keys()
        .next()
        .expect("netting set")
        .clone();
    if let Some(margin) = result.by_netting_set.get_mut(&overflow_key) {
        margin.position_count = usize::MAX;
    }
    assert!(
        result.to_table().is_err(),
        "a count beyond i64 must be rejected"
    );
}

#[test]
fn materialization_table_reports_counters_and_phase_timings() {
    let mut report = MaterializationReport {
        report: ValidationReport::default(),
        unique_instruments: 2,
        positions: 5,
        dependencies: 7,
        cache_hits: 3,
        input_bytes: 4_096,
        timing_available: true,
        phase_nanos: MaterializationPhases {
            parse: 10,
            validate_versions: 20,
            decode_instruments: 30,
            build_positions: 40,
            index_build: 50,
        },
    };

    let table = report.to_table().expect("materialization table");
    let columns = [
        "unique_instruments",
        "positions",
        "dependencies",
        "cache_hits",
        "input_bytes",
        "truncated",
        "timing_available",
        "phase_parse_nanos",
        "phase_validate_versions_nanos",
        "phase_decode_instruments_nanos",
        "phase_build_positions_nanos",
        "phase_index_build_nanos",
    ];
    assert_shape(&table, &columns, 1);
    for (column, expected) in [
        ("unique_instruments", 2),
        ("positions", 5),
        ("dependencies", 7),
        ("cache_hits", 3),
        ("input_bytes", 4_096),
        ("phase_parse_nanos", 10),
        ("phase_validate_versions_nanos", 20),
        ("phase_decode_instruments_nanos", 30),
        ("phase_build_positions_nanos", 40),
        ("phase_index_build_nanos", 50),
    ] {
        assert_eq!(opt_int(&table, column), [Some(expected)], "{column}");
    }
    assert_eq!(opt_bool(&table, "truncated"), [Some(false)]);
    assert_eq!(opt_bool(&table, "timing_available"), [Some(true)]);

    report.phase_nanos.parse = u64::MAX;
    assert!(
        report.to_table().is_err(),
        "a duration beyond i64 must be rejected"
    );
}

#[test]
fn position_metrics_table_has_one_column_per_requested_metric() {
    let mut by_position = IndexMap::new();
    for (position, currency, values) in [
        ("BOND", Currency::USD, vec![("dv01", -8.0), ("cs01", -3.0)]),
        ("SWAP", Currency::EUR, vec![("dv01", 5.0)]),
    ] {
        by_position.insert(
            PositionId::new(position),
            PositionMetrics {
                currency,
                metrics: values
                    .into_iter()
                    .map(|(key, value)| (MetricId::custom(key), value))
                    .collect(),
                metric_failure: None,
                metric_bases: Default::default(),
                metric_conventions: IndexMap::new(),
                unrepresentable_metrics: Vec::new(),
            },
        );
    }
    let metrics = PortfolioMetrics {
        by_position,
        ..Default::default()
    };
    let table = metrics
        .to_position_metrics_table(&[MetricId::custom("dv01"), MetricId::custom("cs01")])
        .expect("table");
    assert_shape(&table, &["position_id", "currency", "dv01", "cs01"], 2);
    assert_eq!(text(&table, "position_id"), ["BOND", "SWAP"]);
    assert_eq!(text(&table, "currency"), ["USD", "EUR"]);
    assert_eq!(opt_float(&table, "dv01"), [Some(-8.0), Some(5.0)]);
    assert_eq!(opt_float(&table, "cs01"), [Some(-3.0), None]);
}

#[test]
fn frtb_quote_delta_and_portfolio_tables_delegate_to_sensitivities() {
    const FRTB_COLUMNS: [&str; 11] = [
        "risk_class",
        "bucket",
        "tenor",
        "issuer",
        "kind",
        "amount",
        "curve_id",
        "sector",
        "seniority",
        "maturity_years",
        "pnl_adjustment",
    ];

    // Empty FRTB run via the real production entry point preserves all 11 columns.
    let empty_book = Portfolio::builder("EMPTY_FRTB")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("ENTITY_A"))
        .build()
        .expect("empty portfolio");
    let empty_report = portfolio_frtb_sensitivities(
        &empty_book,
        &MarketContext::new(),
        &FinstackConfig::default(),
        &PortfolioFrtbConfig {
            girr_targets: Vec::new(),
            csr_sources: Vec::new(),
        },
    )
    .expect("empty frtb");
    assert_shape(
        &empty_report.to_table().expect("empty combined table"),
        &FRTB_COLUMNS,
        0,
    );
    assert_shape(
        &empty_report.girr.to_table().expect("empty girr table"),
        &FRTB_COLUMNS,
        0,
    );
    assert_shape(
        &empty_report.csr.to_table().expect("empty csr table"),
        &FRTB_COLUMNS,
        0,
    );

    // Populated GIRR, CSR, and combined results match FrtbSensitivities::to_table exactly.
    let mut girr_sens = FrtbSensitivities::new(Currency::USD);
    girr_sens
        .add_girr_delta(Currency::USD, "USD-OIS", "5Y", -12_500.0)
        .expect("girr delta");
    let mut csr_sens = FrtbSensitivities::new(Currency::USD);
    csr_sens
        .add_csr_nonsec_delta("ACME", 4, "5Y", "ACME-CDS", 3_250.0)
        .expect("csr delta");
    let mut combined_sens = girr_sens.clone();
    combined_sens.csr_nonsec_delta = csr_sens.csr_nonsec_delta.clone();

    let girr = GirrQuoteDelta {
        as_of: base_date(),
        portfolio_id: "FRTB_BOOK".into(),
        market_hash: "mkt-hash".into(),
        pricing_hash: "cfg-hash".into(),
        sensitivities: girr_sens,
        quote_risk: Vec::new(),
    };
    let csr = CsrQuoteDelta {
        as_of: base_date(),
        portfolio_id: "FRTB_BOOK".into(),
        market_hash: "mkt-hash".into(),
        pricing_hash: "cfg-hash".into(),
        sources: Vec::new(),
        quote_risk: Vec::new(),
        sensitivities: csr_sens,
    };
    let combined = PortfolioFrtbSensitivitiesResult {
        sensitivities: combined_sens,
        girr: girr.clone(),
        csr: csr.clone(),
        positions_mapped: 2,
        positions_unmapped: Vec::new(),
    };

    let girr_table = girr.to_table().expect("girr table");
    assert_shape(&girr_table, &FRTB_COLUMNS, 1);
    assert_eq!(text(&girr_table, "risk_class"), ["girr"]);
    assert_eq!(opt_text(&girr_table, "bucket"), [None]);
    assert_eq!(opt_text(&girr_table, "issuer"), [Some("USD".to_owned())]);
    assert_eq!(opt_text(&girr_table, "tenor"), [Some("5Y".to_owned())]);
    assert_eq!(float(&girr_table, "amount"), [-12_500.0]);
    assert_eq!(
        opt_text(&girr_table, "curve_id"),
        [Some("USD-OIS".to_owned())]
    );

    let csr_table = csr.to_table().expect("csr table");
    assert_shape(&csr_table, &FRTB_COLUMNS, 1);
    assert_eq!(text(&csr_table, "risk_class"), ["csr_non_sec"]);
    assert_eq!(opt_text(&csr_table, "bucket"), [Some("4".to_owned())]);
    assert_eq!(opt_text(&csr_table, "issuer"), [Some("ACME".to_owned())]);
    assert_eq!(
        opt_text(&csr_table, "tenor"),
        [Some("5Y/ACME-CDS".to_owned())]
    );
    assert_eq!(float(&csr_table, "amount"), [3_250.0]);
    assert_eq!(opt_text(&csr_table, "curve_id"), [None]);

    let combined_table = combined.to_table().expect("combined table");
    assert_shape(&combined_table, &FRTB_COLUMNS, 2);
    assert_eq!(
        combined_table,
        combined.sensitivities.to_table().expect("direct table")
    );
}
