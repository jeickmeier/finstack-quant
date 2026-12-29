//! Portfolio JSON Schema artifact registry and packaging.

use crate::exposure::{ExposureCashVm, ExposureSimulationConfig};
use crate::fi_attribution::FiPositionSnapshot;
use crate::frtb::{
    CsrQuoteClassification, CsrQuoteDelta, CsrQuoteSource, GirrQuoteDelta, GirrQuoteTarget,
    PortfolioFrtbConfig, PortfolioFrtbSensitivitiesResult,
};
use crate::{
    PortfolioResult, PortfolioSpec,
    allocation::WeightAllocationResult,
    allocation::WeightAllocationSpec,
    attribution::{AttributionPeriodConfig, ReconciliationReport, ReportingBasis},
    brinson::{BrinsonAttributionSource, CarinoLinkedAttribution, SectorPeriod},
    cashflows::CashflowAggregationOptions,
    cashflows::PortfolioCashflows,
    credit_decision::{CreditAllocation, CreditAllocationSpec, CreditPolicies, CreditPoliciesSpec},
    dependencies::MarketFactorKey,
    excess_return::CellConfig,
    excess_return::DurationCellTable,
    excess_return::ExcessReturnPosition,
    excess_return::ExcessReturnResult,
    excess_return::ReferenceReturn,
    factor_brinson::FactorBrinsonInput,
    factor_brinson::FactorBrinsonResult,
    factor_model::CreditVolReport,
    factor_model::FactorAssignmentReport,
    factor_model::PositionChange,
    factor_model::StressPnl,
    factor_model::StressResult,
    factor_model::WhatIfResult,
    fi_attribution::FiAttributionConfig,
    fi_attribution::FiCarinoLinkedResult,
    grid_attribution::{GridAttributionSource, GridCarinoLinkedResult, GridPosition},
    margin::PortfolioMarginResult,
    materialization::MaterializationReport,
    materialization::PortfolioMaterializationEnvelope,
    optimization::PortfolioOptimizationResult,
    optimization::PortfolioOptimizationSpec,
    performance::DatedCashflow,
    performance::LinkedReturn,
    performance::TwrrPeriod,
    primitive::PortfolioPrimitiveExposureReport,
    replay::ReplayConfig,
    replay::ReplayResult,
    scenarios::ScenarioAttributionView,
    scenarios::ScenarioPnlBatchItem,
    scenarios::ScenarioRevalueView,
    sensitivity::FactorPnlProfile,
};
use finstack_quant_core::Result;
use finstack_quant_core::schema::{
    ExternalSchemaDefinition, SchemaArtifact, SchemaKind, externalize_schema_definitions,
};
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::results::ValuationResult;
use serde_json::Value;

type MetricSeriesEntry = crate::metrics::MetricSeriesEntry<'static>;

const INSTRUMENT_SCHEMA_URI: &str =
    "https://finstack_quant.dev/schemas/instrument/1/instrument.schema.json";

const INSTRUMENT_JSON_SCHEMA_URI: &str =
    "https://finstack_quant.dev/schemas/common/1/instrument_json.schema.json";

const VALUATION_RESULT_SCHEMA_URI: &str =
    "https://finstack_quant.dev/schemas/results/1/valuation_result.schema.json";

const EXTERNAL_DEFINITIONS: &[ExternalSchemaDefinition] = &[
    ExternalSchemaDefinition::new::<InstrumentEnvelope>(
        "InstrumentEnvelope",
        INSTRUMENT_SCHEMA_URI,
    ),
    ExternalSchemaDefinition::new::<InstrumentJson>("InstrumentJson", INSTRUMENT_JSON_SCHEMA_URI),
    ExternalSchemaDefinition::new::<ValuationResult>(
        "ValuationResult",
        VALUATION_RESULT_SCHEMA_URI,
    ),
];

/// Replace embedded instrument and valuation-result definitions with references
/// to their published valuations artifacts.
///
/// # Arguments
///
/// * `schema` - Generated portfolio schema to repoint in place.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if a replaced definition
/// is not assertion-equivalent to the published artifact.
fn package_materialization_schema(schema: &mut Value) -> Result<()> {
    externalize_schema_definitions(schema, EXTERNAL_DEFINITIONS)
}

/// The one-deposit fixture used by the portfolio materialization examples.
pub(super) fn example_portfolio() -> Result<crate::Portfolio> {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use std::sync::Arc;

    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example as-of date: {error}"))
        })?;
    let maturity =
        finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::February, 1)
            .map_err(|error| {
                finstack_quant_core::Error::Internal(format!(
                    "build example maturity date: {error}"
                ))
            })?;

    let deposit = Deposit::builder()
        .id("DEP_1M".into())
        .notional(Money::from((1000000_i64, Currency::USD)))
        .start_date(as_of)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD-OIS".into())
        .build()
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example deposit: {error}"))
        })?;

    let position = crate::position::Position::new(
        "POS_001",
        "ACME_CORP",
        "DEP_1M",
        Arc::new(deposit),
        1.0,
        crate::position::PositionUnit::Units,
    )
    .map_err(|error| {
        finstack_quant_core::Error::Internal(format!("build example position: {error}"))
    })?;

    crate::Portfolio::builder("EXAMPLE_FUND")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(crate::types::Entity::new("ACME_CORP"))
        .position(position)
        .build()
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example portfolio: {error}"))
        })
}

/// A one-position portfolio bundle, materialized from the public builder.
///
/// Built from real constructors and then round-tripped through
/// [`Portfolio::to_materialization`](crate::Portfolio::to_materialization), so
/// the published example is a payload the loader actually accepts rather than
/// hand-written JSON that can drift.
fn materialization_examples() -> Result<Vec<Value>> {
    let portfolio = example_portfolio()?;
    let envelope = portfolio.to_materialization().map_err(|error| {
        finstack_quant_core::Error::Internal(format!("materialize example portfolio: {error}"))
    })?;
    let value = serde_json::to_value(&envelope).map_err(|error| {
        finstack_quant_core::Error::Internal(format!("serialize example portfolio: {error}"))
    })?;
    Ok(vec![value])
}

/// A canonical optimizer result: a single rebalancing trade.
fn optimization_result_examples() -> Result<Vec<Value>> {
    use indexmap::IndexMap;

    let position: crate::types::PositionId = "POS_001".into();
    let mut optimal = IndexMap::new();
    optimal.insert(position.clone(), 0.60);
    let mut current = IndexMap::new();
    current.insert(position.clone(), 0.55);
    let mut deltas = IndexMap::new();
    deltas.insert(position.clone(), 0.05);
    let mut quantities = IndexMap::new();
    quantities.insert(position.clone(), 600_000.0);
    let mut slacks = IndexMap::new();
    slacks.insert("max_weight".to_string(), 0.40);

    let result = crate::optimization::PortfolioOptimizationResult {
        meta: finstack_quant_core::config::ResultsMeta::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        status: crate::optimization::OptimizationStatus::Optimal,
        label: None,
        objective_value: 0.0425,
        turnover: 0.05,
        optimal_weights: optimal,
        current_weights: current,
        weight_deltas: deltas,
        implied_quantities: quantities,
        trades: vec![crate::optimization::TradeSpec {
            position_id: position,
            instrument_id: "DEP_1M".to_string(),
            trade_type: crate::optimization::TradeType::Existing,
            current_quantity: 550_000.0,
            target_quantity: 600_000.0,
            delta_quantity: 50_000.0,
            direction: crate::optimization::TradeDirection::Buy,
            current_weight: 0.55,
            target_weight: 0.60,
        }],
        constraint_slacks: slacks,
        binding_constraints: Vec::new(),
        degraded_positions: Vec::new(),
        missing_metric_positions: Vec::new(),
    };
    let value = serde_json::to_value(&result).map_err(|error| {
        finstack_quant_core::Error::Internal(format!(
            "serialize optimization result example: {error}"
        ))
    })?;
    Ok(vec![value])
}

/// The crate's complete schema registry, sorted by artifact path.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        MaterializationReport,
        "portfolio",
        "materialization_report",
        Output,
        "Outcome metadata for one successful portfolio materialization.",
        title = "Materialization Report"
    )
    .with_summary("Retained diagnostics, bundle counts and phase timings from a portfolio load.")
    .with_examples(super::examples::materialization_report),
    finstack_quant_core::schema_artifact!(
        PortfolioMaterializationEnvelope,
        "portfolio",
        "portfolio_materialization",
        Component,
        "Strict, versioned, content-addressed portfolio materialization bundle.",
        title = "Portfolio Materialization Envelope"
    )
    .with_packager(package_materialization_schema)
    .with_kind(SchemaKind::Input)
    .with_summary("Positions, books and their instruments as one content-addressed bundle.")
    .with_examples(materialization_examples),
    finstack_quant_core::schema_artifact!(
        PortfolioOptimizationResult,
        "portfolio",
        "portfolio_optimization_result",
        Output,
        "Canonical typed v1 output from portfolio optimization.",
        title = "Portfolio Optimization Result"
    )
    .with_summary("Optimizer weights and diagnostics.")
    .with_examples(optimization_result_examples),
    finstack_quant_core::schema_artifact!(
        AttributionPeriodConfig,
        "portfolio",
        "attribution_period_config",
        Input,
        "Period dates, reporting currency, and basis for single-period Brinson-Fachler and grid attribution."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::attribution_period_config),
    finstack_quant_core::schema_artifact!(
        BrinsonAttributionSource,
        "portfolio",
        "brinson_attribution_source",
        Input,
        "Period config and sector weights/returns for Brinson-Fachler attribution."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::brinson_attribution_source),
    finstack_quant_core::schema_artifact!(
        CarinoLinkedAttribution,
        "portfolio",
        "carino_linked_attribution",
        Output,
        "Compounded portfolio vs. benchmark return and Carino-linked effects across multiple periods."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::carino_linked_attribution),
    finstack_quant_core::schema_artifact!(
        CashflowAggregationOptions,
        "portfolio",
        "cashflow_aggregation_options",
        Input,
        "Options for `aggregate_full_cashflows`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::cashflow_aggregation_options),
    finstack_quant_core::schema_artifact!(
        CellConfig,
        "portfolio",
        "cell_config",
        Input,
        "Configuration for `cell_returns_from_reference`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::cell_config),
    finstack_quant_core::schema_artifact!(
        CreditAllocation,
        "portfolio",
        "credit_allocation",
        Output,
        "Single credit ticket and independently checked post-trade balances."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::credit_allocation),
    finstack_quant_core::schema_artifact!(
        CreditAllocationSpec,
        "portfolio",
        "credit_allocation_spec",
        Input,
        "Dated funded credit book, eligible facilities and hard allocation limits."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::credit_allocation_spec),
    finstack_quant_core::schema_artifact!(
        CreditPolicies,
        "portfolio",
        "credit_policies",
        Output,
        "The recommended credit ticket beside no trade, equal amounts and the incumbent policy."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::credit_policies),
    finstack_quant_core::schema_artifact!(
        CreditPoliciesSpec,
        "portfolio",
        "credit_policies_spec",
        Input,
        "One credit opportunity set with an optional incumbent policy and realized returns."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::credit_policies_spec),
    finstack_quant_core::schema_artifact!(
        CreditVolReport,
        "portfolio",
        "credit_vol_report",
        Output,
        "Aggregated credit risk grouped by hierarchy level."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::credit_vol_report),
    finstack_quant_core::schema_artifact!(
        DatedCashflow,
        "portfolio",
        "dated_cashflow",
        Input,
        "A dated cashflow amount for money-weighted return calculations."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::dated_cashflow),
    finstack_quant_core::schema_artifact!(
        DurationCellTable,
        "portfolio",
        "duration_cell_table",
        Output,
        "A full duration-cell base-return curve built from a reference universe."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::duration_cell_table),
    finstack_quant_core::schema_artifact!(
        ExcessReturnPosition,
        "portfolio",
        "excess_return_position",
        Input,
        "One position's beginning-of-period duration, weight and realized total return, the input to `excess_returns`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::excess_return_position),
    finstack_quant_core::schema_artifact!(
        ExcessReturnResult,
        "portfolio",
        "excess_return_result",
        Output,
        "Per-position and portfolio-level duration-matched credit excess return result, produced by `excess_returns`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::excess_return_result),
    finstack_quant_core::schema_artifact!(
        FactorAssignmentReport,
        "portfolio",
        "factor_assignment_report",
        Output,
        "Assignment results for a portfolio-level factor mapping pass."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::factor_assignment_report),
    finstack_quant_core::schema_artifact!(
        FactorBrinsonInput,
        "portfolio",
        "factor_brinson_input",
        Input,
        "Inputs to `factor_brinson_attribution`: per-asset returns, a factor exposure matrix, and portfolio/benchmark weights."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::factor_brinson_input),
    finstack_quant_core::schema_artifact!(
        FactorBrinsonResult,
        "portfolio",
        "factor_brinson_result",
        Output,
        "Factor-Brinson unified attribution result."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::factor_brinson_result),
    finstack_quant_core::schema_artifact!(
        FactorPnlProfile,
        "portfolio",
        "factor_pnl_profile",
        Output,
        "P&L profile for one factor across a scenario grid."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::factor_pnl_profile),
    finstack_quant_core::schema_artifact!(
        FiAttributionConfig,
        "portfolio",
        "fi_attribution_config",
        Input,
        "Configuration for `campisi_attribution`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::fi_attribution_config),
    finstack_quant_core::schema_artifact!(
        FiPositionSnapshot,
        "portfolio",
        "fi_position_snapshot",
        Input,
        "Dated position inputs with exact signed weight and matched Campisi quote experiments."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::fi_position_snapshot),
    finstack_quant_core::schema_artifact!(
        FiCarinoLinkedResult,
        "portfolio",
        "fi_carino_linked_result",
        Output,
        "Multi-period Carino-linked Campisi attribution."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::fi_carino_linked_result),
    finstack_quant_core::schema_artifact!(
        GridAttributionSource,
        "portfolio",
        "grid_attribution_source",
        Input,
        "Period config and portfolio/benchmark positions for hierarchical grid attribution."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::grid_attribution_source),
    finstack_quant_core::schema_artifact!(
        GridCarinoLinkedResult,
        "portfolio",
        "grid_carino_linked_result",
        Output,
        "Multi-period Carino-linked hierarchical grid attribution."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::grid_carino_linked_result),
    finstack_quant_core::schema_artifact!(
        GridPosition,
        "portfolio",
        "grid_position",
        Input,
        "One position (or pre-aggregated bucket) in a duration-cell x sector grid, for one period and one side (portfolio or benchmark)."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::grid_position),
    finstack_quant_core::schema_artifact!(
        LinkedReturn,
        "portfolio",
        "linked_return",
        Output,
        "Result of geometrically linking sub-period returns."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::linked_return),
    finstack_quant_core::schema_artifact!(
        MarketFactorKey,
        "portfolio",
        "market_factor_key",
        Component,
        "Normalized market factor key for portfolio-level dependency tracking."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::market_factor_key),
    finstack_quant_core::schema_artifact!(
        PortfolioCashflows,
        "portfolio",
        "portfolio_cashflows",
        Component,
        "Rich portfolio cashflow ladder preserving event classifications."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::portfolio_cashflows),

    finstack_quant_core::schema_artifact!(
        ExposureCashVm, "portfolio", "exposure_cash_vm", Input,
        "Cash variation margin terms and signed settled balance at exposure valuation."
    )
    .with_examples(super::margin_examples::exposure_cash_vm),
    finstack_quant_core::schema_artifact!(
        ExposureSimulationConfig, "portfolio", "exposure_simulation_config", Input,
        "Dated simulated market states, factor mappings, legal scope and optional cash collateral."
    )
    .with_examples(super::margin_examples::exposure_simulation_config),
    finstack_quant_core::schema_artifact!(
        PortfolioFrtbConfig, "portfolio", "portfolio_frtb_config", Input,
        "Exact sources for ordinary portfolio GIRR yield and single-name CDS CSR delta."
    )
    .with_examples(super::margin_examples::portfolio_frtb_config),
    finstack_quant_core::schema_artifact!(
        PortfolioFrtbSensitivitiesResult, "portfolio", "portfolio_frtb_sensitivities_result", Output,
        "Qualified ordinary portfolio delta grids, evidence and position coverage."
    )
    .with_examples(super::margin_examples::portfolio_frtb_sensitivities_result),
    finstack_quant_core::schema_artifact!(
        CsrQuoteClassification, "portfolio", "csr_quote_classification", Input,
        "Dated issuer identity and approved ordinary CSR risk bucket."
    )
    .with_examples(super::margin_examples::csr_quote_classification),
    finstack_quant_core::schema_artifact!(
        CsrQuoteSource, "portfolio", "csr_quote_source", Input,
        "Qualified issuer curve and binding for each of five non-securitisation CSR vertices."
    )
    .with_examples(super::margin_examples::csr_quote_source),
    finstack_quant_core::schema_artifact!(
        CsrQuoteDelta, "portfolio", "csr_quote_delta", Output,
        "Ordinary non-securitisation CSR sensitivities and signed issuer CDS quote reprices."
    )
    .with_examples(super::margin_examples::csr_quote_delta),
    finstack_quant_core::schema_artifact!(
        GirrQuoteTarget, "portfolio", "girr_quote_target", Input,
        "Exact ordinary GIRR quote mapping at one regulatory vertex."
    )
    .with_examples(super::margin_examples::girr_quote_target),
    finstack_quant_core::schema_artifact!(
        GirrQuoteDelta, "portfolio", "girr_quote_delta", Output,
        "Ordinary GIRR regulatory inputs and their signed position-level quote reprices."
    )
    .with_examples(super::margin_examples::girr_quote_delta),
    finstack_quant_core::schema_artifact!(
        PortfolioMarginResult,
        "portfolio",
        "portfolio_margin_result",
        Output,
        "Portfolio-wide margin calculation results."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::portfolio_margin_result),
    finstack_quant_core::schema_artifact!(
        PortfolioOptimizationSpec,
        "portfolio",
        "portfolio_optimization_spec",
        Input,
        "JSON-serializable specification for a portfolio optimization problem."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::portfolio_optimization_spec),
    finstack_quant_core::schema_artifact!(
        PortfolioPrimitiveExposureReport,
        "portfolio",
        "portfolio_primitive_exposure_report",
        Output,
        "Portfolio primitive decomposition retaining both path and concentration views."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::portfolio_primitive_exposure_report),
    finstack_quant_core::schema_artifact!(
        MetricSeriesEntry,
        "portfolio",
        "metric_series_entry",
        Output,
        "One decoded portfolio risk coordinate with basis, coverage and per-entity totals."
    )
    .with_examples(super::examples::metric_series_entry),
    finstack_quant_core::schema_artifact!(
        PortfolioResult,
        "portfolio",
        "portfolio_result",
        Output,
        "Complete results from portfolio evaluation."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::portfolio_result),
    finstack_quant_core::schema_artifact!(
        PortfolioSpec,
        "portfolio",
        "portfolio_spec",
        Input,
        "Portfolio document: identity, base currency, valuation date, entities and positions with their instruments."
    )
    .with_packager(package_materialization_schema)
    .with_summary("Entities and positions with their instruments, as the bare document a portfolio is loaded from.")
    .with_examples(super::examples::portfolio_spec),
    finstack_quant_core::schema_artifact!(
        PositionChange,
        "portfolio",
        "position_change",
        Input,
        "Position edits supported by `FactorModel::position_what_if`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::position_change),
    finstack_quant_core::schema_artifact!(
        ReconciliationReport,
        "portfolio",
        "reconciliation_report",
        Output,
        "Report from reconciling an attribution's effect buckets against its total."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::reconciliation_report),
    finstack_quant_core::schema_artifact!(
        ReferenceReturn,
        "portfolio",
        "reference_return",
        Input,
        "One reference instrument's duration and period total return for duration-cell base-return construction."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::reference_return),
    finstack_quant_core::schema_artifact!(
        ReplayConfig,
        "portfolio",
        "replay_config",
        Input,
        "Configuration for a replay run."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::replay_config),
    finstack_quant_core::schema_artifact!(
        ReplayResult,
        "portfolio",
        "replay_result",
        Output,
        "Full output of a replay run."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::replay_result),
    finstack_quant_core::schema_artifact!(
        ReportingBasis,
        "portfolio",
        "reporting_basis",
        Component,
        "Common return, valuation, FX and fee conventions for both sides of an attribution comparison."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::reporting_basis),
    finstack_quant_core::schema_artifact!(
        ScenarioPnlBatchItem,
        "portfolio",
        "scenario_pnl_batch_item",
        Output,
        "One scenario's P&L with its provenance: one entry of `scenario_pnl`."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::scenario_pnl_batch_item),
    finstack_quant_core::schema_artifact!(
        ScenarioAttributionView,
        "portfolio",
        "scenario_attribution_view",
        Output,
        "Ordered portfolio scenario attribution and stressed revaluation."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::scenario_attribution_view),
    finstack_quant_core::schema_artifact!(
        ScenarioRevalueView,
        "portfolio",
        "scenario_revalue_view",
        Output,
        "Scenario-and-revalue view returned by binding surfaces."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::scenario_revalue_view),
    finstack_quant_core::schema_artifact!(
        SectorPeriod,
        "portfolio",
        "sector_period",
        Input,
        "Per-sector portfolio and benchmark weights and returns for a single attribution period."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::sector_period),
    finstack_quant_core::schema_artifact!(
        StressPnl,
        "portfolio",
        "stress_pnl",
        Output,
        "P&L-only result of a factor-stress scenario."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::stress_pnl),
    finstack_quant_core::schema_artifact!(
        StressResult,
        "portfolio",
        "stress_result",
        Output,
        "Result of a factor-stress scenario."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::stress_result),
    finstack_quant_core::schema_artifact!(
        TwrrPeriod,
        "portfolio",
        "twrr_period",
        Input,
        "A single sub-period of a portfolio, with the information needed to compute a Modified-Dietz return."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::twrr_period),
    finstack_quant_core::schema_artifact!(
        WeightAllocationResult,
        "portfolio",
        "weight_allocation_result",
        Output,
        "Strategy allocation result."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::weight_allocation_result),
    finstack_quant_core::schema_artifact!(
        WeightAllocationSpec,
        "portfolio",
        "weight_allocation_spec",
        Input,
        "JSON specification for strategy-level allocation."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::weight_allocation_spec),
    finstack_quant_core::schema_artifact!(
        WhatIfResult,
        "portfolio",
        "what_if_result",
        Output,
        "Result of a position what-if scenario."
    )
    .with_packager(package_materialization_schema)
    .with_examples(super::examples::what_if_result),
];
