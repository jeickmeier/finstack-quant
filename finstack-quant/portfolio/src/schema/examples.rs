//! Canonical example payloads for the portfolio component and result artifacts.
//!
//! Analytics outputs are computed by running the analytic on the neighbouring
//! input example, so each input/output pair stays consistent. Engine outputs
//! that need a calibrated market to produce are literal JSON, round-tripped
//! through the contract type so a payload the type rejects cannot be published;
//! they describe the one-deposit portfolio of the materialization example.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::schema::{example, example_from_json};
use serde_json::{Value, json};
use time::macros::date;

fn usd(amount: &str) -> Value {
    json!({"amount": amount, "currency": "USD"})
}

/// The valuation of the example portfolio's single deposit position.
fn valuation() -> Value {
    json!({
        "as_of": "2024-01-01",
        "position_values": {
            "POS_001": {
                "position_id": "POS_001",
                "entity_id": "ACME_CORP",
                "value_native": usd("1000125.50"),
                "value_base": usd("1000125.50"),
                "metric_scale": 1.0,
                "risk_metrics_complete": true
            }
        },
        "total_base_currency": usd("1000125.50"),
        "by_entity": {"ACME_CORP": usd("1000125.50")},
        "fx_collapse_policy": "cashflow_date"
    })
}

/// A two-factor variance decomposition of a two-position book.
fn risk_decomposition(
    first: [f64; 2],
    second: [f64; 2],
) -> Result<finstack_quant_factor::risk::RiskDecomposition> {
    use finstack_quant_factor::{
        FactorBasis, FactorCoordinate, FactorCovarianceMatrix, FactorId, RiskMeasure,
        SensitivityMatrix, risk::decompose_factors,
    };

    let ids = vec![FactorId::new("USD-RATES"), FactorId::new("IG-CREDIT")];
    let sensitivities = SensitivityMatrix::from_rows(
        vec!["POS_001".to_string(), "POS_002".to_string()],
        ids.clone(),
        vec![first.to_vec(), second.to_vec()],
    )?;
    let covariance = FactorCovarianceMatrix::new(ids, vec![0.15625, 0.0, 0.0, 0.0625])?;
    let units = vec![FactorCoordinate::RatesBp, FactorCoordinate::CreditBp];
    decompose_factors(
        &sensitivities,
        &covariance,
        &RiskMeasure::Variance,
        &FactorBasis {
            reporting_currency: Currency::USD,
            horizon_years: 1.0,
            sensitivity_units: units.clone(),
            covariance_units: units,
        },
    )
}

pub(super) fn materialization_report() -> Result<Vec<Value>> {
    example_from_json::<crate::materialization::MaterializationReport>(json!({
        "report": {"diagnostics": [], "truncated": false, "max_diagnostics": 256, "has_errors": false},
        "unique_instruments": 1,
        "positions": 1,
        "dependencies": 1,
        "cache_hits": 0,
        "input_bytes": 1024,
        "timing_available": false,
        "phase_nanos": {
            "parse": 0,
            "validate_versions": 0,
            "decode_instruments": 0,
            "build_positions": 0,
            "index_build": 0
        }
    }))
}

// ---------------------------------------------------------------------------
// Brinson-Fachler
// ---------------------------------------------------------------------------

fn brinson_basis() -> crate::attribution::ReportingBasis {
    crate::attribution::ReportingBasis {
        portfolio_series_id: "PORT".into(),
        benchmark_series_id: "BENCH".into(),
        return_policy: "reinvested_total_return".into(),
        valuation: "USD-eod".into(),
        fx: "USD".into(),
        fees: "gross".into(),
    }
}

pub(super) fn reporting_basis() -> Result<Vec<Value>> {
    example(&brinson_basis())
}

pub(super) fn attribution_period_config() -> Result<Vec<Value>> {
    example(&crate::attribution::AttributionPeriodConfig {
        start: date!(2025 - 01 - 01),
        end: date!(2025 - 04 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    })
}

pub(super) fn brinson_attribution_source() -> Result<Vec<Value>> {
    example(&crate::brinson::BrinsonAttributionSource {
        config: crate::attribution::AttributionPeriodConfig {
            start: date!(2025 - 01 - 01),
            end: date!(2025 - 04 - 01),
            currency: Currency::USD,
            basis: brinson_basis(),
        },
        sectors: sector_periods(0.0),
    })
}

fn sector_periods(shift: f64) -> Vec<crate::brinson::SectorPeriod> {
    vec![
        crate::brinson::SectorPeriod {
            sector: "Technology".to_string(),
            portfolio_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                60, 2,
            )),
            benchmark_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                50, 2,
            )),
            portfolio_return: Some(0.040 + shift),
            benchmark_return: Some(0.030 + shift),
        },
        crate::brinson::SectorPeriod {
            sector: "Utilities".to_string(),
            portfolio_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                40, 2,
            )),
            benchmark_weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(
                50, 2,
            )),
            portfolio_return: Some(0.010),
            benchmark_return: Some(0.015),
        },
    ]
}

pub(super) fn sector_period() -> Result<Vec<Value>> {
    example(&sector_periods(0.0)[0])
}

/// Two periods of [`sector_period`]-style inputs, attributed and linked.
pub(super) fn carino_linked_attribution() -> Result<Vec<Value>> {
    let c1 = crate::attribution::AttributionPeriodConfig {
        start: date!(2025 - 01 - 01),
        end: date!(2025 - 04 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let c2 = crate::attribution::AttributionPeriodConfig {
        start: date!(2025 - 04 - 01),
        end: date!(2025 - 07 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let periods = [
        crate::brinson::brinson_fachler(&sector_periods(0.0), &c1)?,
        crate::brinson::brinson_fachler(&sector_periods(-0.02), &c2)?,
    ];
    example(&crate::brinson::carino_link(&periods)?)
}

// ---------------------------------------------------------------------------
// Duration-matched excess returns
// ---------------------------------------------------------------------------

fn cell_config_value() -> crate::excess_return::CellConfig {
    crate::excess_return::CellConfig { width: 1.0 }
}

fn reference_returns() -> Vec<crate::excess_return::ReferenceReturn> {
    [(2.0, 0.004), (5.0, 0.009), (10.0, 0.015)]
        .into_iter()
        .map(
            |(duration, total_return)| crate::excess_return::ReferenceReturn {
                duration,
                total_return,
            },
        )
        .collect()
}

fn duration_cell_table_value() -> Result<crate::excess_return::DurationCellTable> {
    Ok(crate::excess_return::cell_returns_from_reference(
        &reference_returns(),
        "UST",
        &cell_config_value(),
    )?)
}

fn excess_return_positions() -> Vec<crate::excess_return::ExcessReturnPosition> {
    vec![
        crate::excess_return::ExcessReturnPosition {
            id: "ACME 4.25 2030".to_string(),
            weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(6, 1)),
            duration: 4.6,
            total_return: 0.0112,
        },
        crate::excess_return::ExcessReturnPosition {
            id: "GLOBEX 5.5 2034".to_string(),
            weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(4, 1)),
            duration: 7.4,
            total_return: 0.0131,
        },
    ]
}

pub(super) fn cell_config() -> Result<Vec<Value>> {
    example(&cell_config_value())
}

pub(super) fn reference_return() -> Result<Vec<Value>> {
    example(&reference_returns()[1])
}

pub(super) fn duration_cell_table() -> Result<Vec<Value>> {
    example(&duration_cell_table_value()?)
}

pub(super) fn excess_return_position() -> Result<Vec<Value>> {
    example(&excess_return_positions()[0])
}

pub(super) fn excess_return_result() -> Result<Vec<Value>> {
    example(&crate::excess_return::excess_returns(
        &excess_return_positions(),
        &duration_cell_table_value()?,
    )?)
}

// ---------------------------------------------------------------------------
// Fixed-income (Campisi) attribution
// ---------------------------------------------------------------------------

fn fi_snapshot(
    sector: &str,
    weight: rust_decimal::Decimal,
    spread: f64,
    duration: f64,
    spread_move: f64,
) -> crate::fi_attribution::FiPositionSnapshot {
    use crate::fi_attribution::{FiPositionSnapshot, FiQuote, FiQuoteLeg};
    use finstack_quant_core::{currency::Currency, money::Money, wire::DecimalWire};
    let leg = |basis: &str, sensitivity, start, end| FiQuoteLeg {
        sensitivity_basis: basis.to_owned(),
        duration: sensitivity,
        opening: FiQuote {
            basis: basis.to_owned(),
            rate: start,
        },
        closing: FiQuote {
            basis: basis.to_owned(),
            rate: end,
        },
    };
    FiPositionSnapshot {
        id: sector.to_owned(),
        sector: sector.to_owned(),
        weight: DecimalWire(weight),
        total_return: 0.004 + duration * 0.001 - (duration - 0.2) * spread_move,
        opening_market_value: Money::from((100_i64, Currency::USD)),
        annual_coupon: Money::from((5_i64, Currency::USD)),
        treasury: Some(leg("UST:5Y:PAR", duration, 0.04, 0.039)),
        spread: Some(leg(
            "USD-OIS:Z:ACT365:MATURITY",
            duration - 0.2,
            spread,
            spread + spread_move,
        )),
    }
}

fn fi_period_result(
    delta_spread: f64,
    config: &crate::fi_attribution::FiAttributionConfig,
) -> Result<crate::fi_attribution::FiAttributionResult> {
    use rust_decimal::Decimal;
    let portfolio = [
        fi_snapshot("Industrials", Decimal::new(6, 1), 0.012, 5.6, delta_spread),
        fi_snapshot("Financials", Decimal::new(4, 1), 0.015, 4.4, 0.0),
    ];
    let benchmark = [
        fi_snapshot("Industrials", Decimal::new(5, 1), 0.011, 5.0, delta_spread),
        fi_snapshot("Financials", Decimal::new(5, 1), 0.014, 4.0, 0.0),
    ];
    Ok(crate::fi_attribution::campisi_attribution(
        &portfolio, &benchmark, config,
    )?)
}

fn fi_config_value() -> crate::fi_attribution::FiAttributionConfig {
    use finstack_quant_core::currency::Currency;
    use time::macros::date;
    crate::fi_attribution::FiAttributionConfig {
        start: date!(2025 - 01 - 02),
        end: date!(2025 - 02 - 03),
        currency: Currency::USD,
        basis: crate::attribution::ReportingBasis {
            portfolio_series_id: "portfolio".into(),
            benchmark_series_id: "benchmark".into(),
            return_policy: "gross-reinvested-total-return".to_owned(),
            valuation: "settlement-dirty".to_owned(),
            fx: "USD-native".to_owned(),
            fees: "gross-of-fees".to_owned(),
        },
        sectors: vec!["Industrials".to_owned(), "Financials".to_owned()],
    }
}

pub(super) fn fi_attribution_config() -> Result<Vec<Value>> {
    example(&fi_config_value())
}

pub(super) fn fi_position_snapshot() -> Result<Vec<Value>> {
    example(&fi_snapshot(
        "Industrials",
        rust_decimal::Decimal::ONE,
        0.012,
        5.6,
        0.001,
    ))
}

pub(super) fn fi_carino_linked_result() -> Result<Vec<Value>> {
    let first = fi_config_value();
    let second = crate::fi_attribution::FiAttributionConfig {
        start: first.end,
        end: time::macros::date!(2025 - 03 - 03),
        ..first.clone()
    };
    example(&crate::fi_attribution::campisi_carino_link(&[
        fi_period_result(-0.0005, &first)?,
        fi_period_result(0.0003, &second)?,
    ])?)
}

// ---------------------------------------------------------------------------
// Curve x sector grid attribution
// ---------------------------------------------------------------------------

pub(super) fn grid_attribution_source() -> Result<Vec<Value>> {
    example(&crate::grid_attribution::GridAttributionSource {
        config: crate::attribution::AttributionPeriodConfig {
            start: date!(2025 - 01 - 01),
            end: date!(2025 - 04 - 01),
            currency: Currency::USD,
            basis: brinson_basis(),
        },
        portfolio: grid_positions(1, 0.001),
        benchmark: grid_positions(0, 0.0),
    })
}

fn grid_positions(tilt_tenths: i64, alpha: f64) -> Vec<crate::grid_attribution::GridPosition> {
    let position = |cell: &str, sector: &str, w_tenths: i64, total_return: f64| {
        crate::grid_attribution::GridPosition {
            cell: cell.to_string(),
            sector: sector.to_string(),
            weight: finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(w_tenths, 1)),
            total_return,
        }
    };
    vec![
        position("0-5y", "Industrials", 5 + tilt_tenths, 0.008 + alpha),
        position("5-10y", "Industrials", 2, 0.013),
        position("5-10y", "Financials", 3 - tilt_tenths, 0.015),
    ]
}

pub(super) fn grid_position() -> Result<Vec<Value>> {
    example(&grid_positions(0, 0.0)[0])
}

pub(super) fn grid_carino_linked_result() -> Result<Vec<Value>> {
    let c1 = crate::attribution::AttributionPeriodConfig {
        start: date!(2025 - 01 - 01),
        end: date!(2025 - 04 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let c2 = crate::attribution::AttributionPeriodConfig {
        start: date!(2025 - 04 - 01),
        end: date!(2025 - 07 - 01),
        currency: Currency::USD,
        basis: brinson_basis(),
    };
    let p1 = crate::grid_attribution::grid_attribution(
        &grid_positions(1, 0.001),
        &grid_positions(0, 0.0),
        &c1,
    )?;
    let p2 = crate::grid_attribution::grid_attribution(
        &grid_positions(1, 0.001),
        &grid_positions(0, 0.0),
        &c2,
    )?;
    example(&crate::grid_attribution::grid_carino_link(&[p1, p2])?)
}

// ---------------------------------------------------------------------------
// Factor Brinson
// ---------------------------------------------------------------------------

fn factor_brinson_input_value() -> crate::factor_brinson::FactorBrinsonInput {
    crate::factor_brinson::FactorBrinsonInput {
        asset_ids: vec!["AAPL".to_string(), "XOM".to_string()],
        asset_returns: vec![0.030, 0.010],
        // Row-major assets x factors.
        exposures: vec![1.2, 0.0, 0.8, 1.0],
        factor_names: vec!["market".to_string(), "energy".to_string()],
        portfolio_weights: vec![
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(7, 1)),
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(3, 1)),
        ],
        benchmark_weights: vec![
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 1)),
            finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 1)),
        ],
    }
}

pub(super) fn factor_brinson_input() -> Result<Vec<Value>> {
    example(&factor_brinson_input_value())
}

/// The attribution of [`factor_brinson_input`].
///
/// The factor returns leave the benchmark no residual, which the Brinson
/// identification of allocation and selection requires.
pub(super) fn factor_brinson_result() -> Result<Vec<Value>> {
    example(&crate::factor_brinson::factor_brinson_attribution(
        &factor_brinson_input_value(),
        &[0.0225, -0.005],
    )?)
}

// ---------------------------------------------------------------------------
// Performance measurement
// ---------------------------------------------------------------------------

pub(super) fn twrr_period() -> Result<Vec<Value>> {
    example_from_json::<crate::performance::TwrrPeriod>(json!({
        "start": "2024-01-01",
        "end": "2024-03-31",
        "beginning_market_value": 1_000_000.0,
        "ending_market_value": 1_062_000.0,
        "cashflows": [{"date": "2024-02-15", "amount": 50_000.0}]
    }))
}

/// Ordinary linking and two identical displays with different terminal states.
pub(super) fn linked_return() -> Result<Vec<Value>> {
    let grid = [
        date!(2023 - 01 - 01),
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        date!(2026 - 01 - 01),
    ];
    let mut cases = example(&crate::performance::twrr_linked(
        &[0.08, -0.03, 0.11],
        &grid,
    )?)?;
    let dates = [
        date!(2021 - 01 - 01),
        date!(2021 - 07 - 01),
        date!(2022 - 01 - 01),
    ];
    for returns in [[-0.9999999990686774; 2], [0.1, -1.0]] {
        cases.extend(example(&crate::performance::twrr_linked(
            &returns, &dates,
        )?)?);
    }
    Ok(cases)
}

pub(super) fn dated_cashflow() -> Result<Vec<Value>> {
    example_from_json::<crate::performance::DatedCashflow>(json!({
        "date": "2024-01-01",
        "amount": -1_000_000.0
    }))
}

// ---------------------------------------------------------------------------
// Cash-funded credit ticket
// ---------------------------------------------------------------------------

fn credit_example() -> Result<crate::credit_decision::CreditAllocationSpec> {
    let facility = |id: &str, funded: f64, max: f64| {
        json!({
            "id":id, "parent":"P", "sector":"tech", "rating":"BB",
            "as_of":"2026-12-14", "funded":funded, "min_funded":funded,
            "max_funded":max, "minimum_ticket":0, "commitment_ratio":1,
            "duration":2, "return_before_loss":0.08, "expected_loss":0.01,
            "stress_loss":0.1, "trade_cost":0.001
        })
    };
    serde_json::from_value(json!({
        "as_of":"2026-12-14", "base_currency":"USD", "horizon_months":12,
        "capital":100_000_000, "cash_return":0.02,
        "limits":{
            "cash_floor":0, "parent_cap":0.1, "sector_cap":1, "rating_cap":1,
            "turnover_cap":1, "loss_limit":1_000_000, "stress_limit":950_000,
            "committed_limit":100_000_000, "duration_limit":10
        },
        "positions":[facility("A",8_000_000.0,8_000_000.0),facility("B",0.0,5_000_000.0)]
    }))
    .map_err(|error| finstack_quant_core::Error::Internal(format!("parse credit example: {error}")))
}

pub(super) fn credit_allocation_spec() -> Result<Vec<Value>> {
    example(&credit_example()?)
}

pub(super) fn credit_allocation() -> Result<Vec<Value>> {
    example(&crate::credit_decision::credit_allocation(
        &credit_example()?,
    )?)
}

/// The incumbent funds 3 million of B, breaking the parent cap and stress limit.
fn credit_policies_example() -> Result<crate::credit_decision::CreditPoliciesSpec> {
    Ok(crate::credit_decision::CreditPoliciesSpec {
        allocation: credit_example()?,
        incumbent: Some([("B".to_owned(), 3_000_000.0)].into()),
        realized: Some([("A".to_owned(), 0.07), ("B".to_owned(), -0.02)].into()),
    })
}

pub(super) fn credit_policies_spec() -> Result<Vec<Value>> {
    example(&credit_policies_example()?)
}

pub(super) fn credit_policies() -> Result<Vec<Value>> {
    example(&crate::credit_decision::credit_policies(
        &credit_policies_example()?,
    )?)
}

// ---------------------------------------------------------------------------
// Strategy weight allocation
// ---------------------------------------------------------------------------

fn weight_allocation_spec_value() -> Result<crate::allocation::WeightAllocationSpec> {
    serde_json::from_value(json!({
        "scheme": "inverse_volatility",
        "total_capital": "10000000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "carry", "returns": [0.010, -0.004, 0.006, 0.002]},
            {"id": "trend", "returns": [0.020, -0.012, 0.015, -0.006]}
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
    .map_err(|error| {
        finstack_quant_core::Error::Internal(format!("parse weight allocation example: {error}"))
    })
}

pub(super) fn weight_allocation_spec() -> Result<Vec<Value>> {
    example(&weight_allocation_spec_value()?)
}

pub(super) fn weight_allocation_result() -> Result<Vec<Value>> {
    example(&crate::allocation::allocate_weights(
        &weight_allocation_spec_value()?,
    )?)
}

// ---------------------------------------------------------------------------
// Valuation, cashflows, margin and scenarios of the example portfolio
// ---------------------------------------------------------------------------

pub(super) fn metric_series_entry() -> Result<Vec<Value>> {
    example_from_json::<crate::metrics::MetricSeriesEntry<'static>>(json!({
        "components": ["USD-OIS", "1y"],
        "complete": true,
        "basis": {"aggregation": "native_money", "shock": "direct_rate"},
        "currency": "USD",
        "theta_period_days": null,
        "missing_positions": [],
        "total": -8.5,
        "by_entity": {"ACME_CORP": -8.5}
    }))
}

pub(super) fn portfolio_result() -> Result<Vec<Value>> {
    use finstack_quant_valuations::metrics::{
        MetricAggregation, MetricBasis, MetricId, ShockBasis,
    };
    use finstack_quant_valuations::results::ValuationResult;
    use std::sync::Arc;

    let mut source: crate::valuation::PortfolioValuation = serde_json::from_value(valuation())
        .map_err(|e| finstack_quant_core::Error::Internal(format!("example valuation: {e}")))?;
    let deposit = source.position_values.get_mut("POS_001").ok_or_else(|| {
        finstack_quant_core::Error::Internal("example deposit position is missing".into())
    })?;
    deposit.metric_bases = Arc::new(
        [(
            MetricId::Dv01,
            MetricBasis::new(MetricAggregation::NativeMoney, ShockBasis::DirectRate),
        )]
        .into(),
    );
    deposit.valuation_result = Some(Arc::new(
        ValuationResult::stamped("DEP_1M", source.as_of, deposit.value_native)
            .with_measures([(MetricId::Dv01, -8.5)].into())?,
    ));
    let report = crate::PortfolioResult::new(source, None).map_err(|e| {
        finstack_quant_core::Error::Internal(format!("example portfolio result: {e}"))
    })?;
    example(&report)
}

/// The one-deposit example portfolio, as the document `Portfolio::to_spec` writes.
pub(super) fn portfolio_spec() -> Result<Vec<Value>> {
    example(&super::example_portfolio()?.to_spec())
}

pub(super) fn cashflow_aggregation_options() -> Result<Vec<Value>> {
    example(&crate::cashflows::CashflowAggregationOptions::default())
}

pub(super) fn portfolio_cashflows() -> Result<Vec<Value>> {
    let event = json!({
        "position_id": "POS_001",
        "instrument_id": "DEP_1M",
        "instrument_type": "deposit",
        "date": "2024-02-01",
        "amount": usd("1004305.56"),
        "kind": "notional",
        "reset_date": null,
        "accrual_factor": 0.0,
        "rate": null
    });
    example_from_json::<crate::cashflows::PortfolioCashflows>(json!({
        "events": [event],
        "by_position": {"POS_001": [event]},
        "by_date": {"2024-02-01": {"USD": {"notional": usd("1004305.56")}}},
        "position_summaries": {
            "POS_001": {
                "position_id": "POS_001",
                "instrument_id": "DEP_1M",
                "instrument_type": "deposit",
                "representation": "contractual",
                "event_count": 1
            }
        },
        "issues": [],
        "fx_collapse_policy": "cip_forward"
    }))
}

pub(super) fn portfolio_margin_result() -> Result<Vec<Value>> {
    example_from_json::<crate::margin::PortfolioMarginResult>(json!({
        "as_of": "2024-01-01",
        "base_currency": "USD",
        "total_initial_margin": usd("2500000"),
        "by_csa": {},
        "total_required_im_collateral": usd("0"),
        "total_im_transfer": usd("0"),
        "total_segregated_im": usd("0"),
        "total_variation_margin": usd("1250000"),
        "total_margin": usd("3750000"),
        "netting_sets": [{
            "netting_set_id": {
                "kind": "bilateral",
                "counterparty_id": "ACME-BANK",
                "csa_id": "CSA-ACME-2024"
            },
            "csa_id": "CSA-ACME-2024",
            "as_of": "2024-01-01",
            "initial_margin": usd("2500000"),
            "variation_margin": usd("1250000"),
            "total_margin": usd("3750000"),
            "position_count": 1,
            "im_methodology": "simm",
            "is_approximate": false,
            "im_breakdown": {}
        }],
        "total_positions": 1,
        "positions_without_margin": 0,
        "degraded_positions": []
    }))
}

/// Maximize value-weighted PV over the example portfolio, fully invested.
pub(super) fn portfolio_optimization_spec() -> Result<Vec<Value>> {
    let portfolio = finstack_quant_core::schema::example_value(
        super::example_portfolio()?.to_spec(),
    )
    .map_err(|error| {
        finstack_quant_core::Error::Internal(format!("serialize example portfolio: {error}"))
    })?;
    example_from_json::<crate::optimization::PortfolioOptimizationSpec>(json!({
        "portfolio": portfolio,
        "objective": {"maximize": {"weighted_sum": {"metric": "pv_base"}}},
        "constraints": [{"budget": {"rhs": 1.0}}],
        "weighting": "value_weight"
    }))
}

pub(super) fn portfolio_primitive_exposure_report() -> Result<Vec<Value>> {
    example_from_json::<crate::primitive::PortfolioPrimitiveExposureReport>(json!({
        "base_currency": "USD",
        "paths": [{
            "position_id": "POS_001",
            "path": ["DEP_1M"],
            "instrument_id": "DEP_1M",
            "instrument_type": "deposit",
            "quantity": 1.0,
            "value": usd("1000125.50"),
            "measures": {"dv01": -8.5}
        }],
        "aggregates": [{
            "instrument_id": "DEP_1M",
            "instrument_type": "deposit",
            "net_quantity": 1.0,
            "gross_quantity": 1.0,
            "net_value": usd("1000125.50"),
            "gross_value": usd("1000125.50"),
            "net_measures": {"dv01": -8.5},
            "gross_measures": {"dv01": 8.5}
        }]
    }))
}

pub(super) fn market_factor_key() -> Result<Vec<Value>> {
    example(&crate::dependencies::MarketFactorKey::Fx {
        base: finstack_quant_core::currency::Currency::EUR,
        quote: finstack_quant_core::currency::Currency::USD,
    })
}

/// One contractual 5% ACT/360 deposit under the scenario catalogue's
/// illustrative parallel 50 bp USD-OIS stress.
fn rates_stress() -> Result<(
    crate::Portfolio,
    finstack_quant_scenarios::ScenarioSpec,
    finstack_quant_core::market_data::context::MarketContext,
)> {
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    let portfolio = super::artifacts::deposit_portfolio(Some(rust_decimal::Decimal::new(5, 2)))?;
    let curve = DiscountCurve::flat(
        "USD-OIS",
        portfolio.as_of,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )?;
    let scenario = finstack_quant_scenarios::ScenarioSpec::from_json(
        r#"{"id":"usd_rates_stress","operations":[{"kind":"curve_parallel_bp","curve_kind":"discount","curve_id":"USD-OIS","bp":50.0}]}"#,
    )?;
    Ok((portfolio, scenario, MarketContext::new().insert(curve)?))
}

pub(super) fn scenario_pnl_batch_item() -> Result<Vec<Value>> {
    let (book, spec, market) = rates_stress()?;
    let batch = crate::scenarios::scenario_pnl(&book, &[spec], &market, &Default::default())?;
    let item = batch.first().ok_or_else(|| {
        finstack_quant_core::Error::Internal("scenario batch missing its rates stress".into())
    })?;
    example(item)
}

pub(super) fn scenario_attribution_view() -> Result<Vec<Value>> {
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    let date = time::macros::date!(2025 - 01 - 02);
    let book = crate::Portfolio::builder("empty")
        .base_currency(Currency::USD)
        .as_of(date)
        .build()?;
    let scenario =
        finstack_quant_scenarios::ScenarioSpec::from_json(r#"{"id":"base","operations":[]}"#)?;
    let view = crate::scenarios::attribute_scenario_pnl(
        &book,
        &scenario,
        &MarketContext::new(),
        &FinstackConfig::default(),
        &finstack_quant_attribution::AttributionMethod::Parallel,
    )?;
    example(&view)
}

pub(super) fn scenario_revalue_view() -> Result<Vec<Value>> {
    let (book, spec, market) = rates_stress()?;
    let view = crate::scenarios::apply_scenario_and_revalue(
        &book,
        &spec,
        &market,
        &Default::default(),
        None,
    )?;
    example(&view)
}

// ---------------------------------------------------------------------------
// Replay
// ---------------------------------------------------------------------------

pub(super) fn replay_config() -> Result<Vec<Value>> {
    example_from_json::<crate::replay::ReplayConfig>(json!({"mode": "pv_and_pnl"}))
}

/// A one-step replay: the first date carries no P&L.
pub(super) fn replay_result() -> Result<Vec<Value>> {
    example_from_json::<crate::replay::ReplayResult>(json!({
        "steps": [{
            "date": "2024-01-01",
            "valuation": valuation(),
            "daily_mtm_pnl": null,
            "cumulative_mtm_pnl": null,
            "attribution": null
        }],
        "summary": {
            "start_date": "2024-01-01",
            "end_date": "2024-01-01",
            "num_steps": 1,
            "start_value": usd("1000125.50"),
            "end_value": usd("1000125.50"),
            "total_mtm_pnl": usd("0"),
            "max_mtm_drawdown": usd("0"),
            "max_mtm_drawdown_fraction": 0.0,
            "max_mtm_drawdown_peak_date": "2024-01-01",
            "max_mtm_drawdown_trough_date": "2024-01-01"
        }
    }))
}

pub(super) fn reconciliation_report() -> Result<Vec<Value>> {
    example(&crate::attribution::ReconciliationReport {
        closure_error: 0.0,
        is_reconciled: true,
        tolerance: 0.01,
    })
}

// ---------------------------------------------------------------------------
// Factor model
// ---------------------------------------------------------------------------

pub(super) fn factor_pnl_profile() -> Result<Vec<Value>> {
    example_from_json::<crate::sensitivity::FactorPnlProfile>(json!({
        "base_currency": "USD",
        "factor_id": "USD-RATES",
        "position_ids": ["POS_001", "POS_002"],
        "shifts": [-1.0, 0.0, 1.0],
        "bump_size": 1.0,
        "coordinate": "rates_bp",
        "bump_units": "rate_bp",
        "position_pnls": [[4_612.0, 7_431.0], [0.0, 0.0], [-4_588.0, -7_369.0]]
    }))
}

pub(super) fn factor_assignment_report() -> Result<Vec<Value>> {
    example_from_json::<crate::factor_model::FactorAssignmentReport>(json!({
        "assignments": [{
            "position_id": "POS_001",
            "evidence": [[
                {"curve": {"id": "USD-OIS", "curve_type": "discount"}},
                {"cascade": [], "selection": {"mapping_table": {"rule": 0, "overlaps": []}}}
            ]],
            "mappings": [[
                {"curve": {"id": "USD-OIS", "curve_type": "discount"}},
                "USD-RATES",
                1.0
            ]]
        }, {
            "position_id": "POS_002",
            "mappings": [],
            "evidence": []
        }],
        "unmatched": [{
            "position_id": "POS_002",
            "dependency": {"spot": {"id": "AAPL"}}
        }]
    }))
}

pub(super) fn credit_vol_report() -> Result<Vec<Value>> {
    example_from_json::<crate::factor_model::CreditVolReport>(json!({
        "reporting_currency": "USD",
        "horizon_years": 1.0,
        "total": 0.0318,
        "measure": "volatility",
        "generic": 0.0120,
        "by_level": [{
            "level_name": "sector",
            "total": 0.0090,
            "by_bucket": {"Financials": 0.0055, "Industrials": 0.0035}
        }],
        "idiosyncratic_total": 0.0108,
        "by_position": null
    }))
}

pub(super) fn position_change() -> Result<Vec<Value>> {
    example(&crate::factor_model::PositionChange::Resize {
        position_id: "POS_001".into(),
        new_quantity: 0.5,
    })
}

pub(super) fn stress_pnl() -> Result<Vec<Value>> {
    example_from_json::<crate::factor_model::StressPnl>(json!({
        "total_pnl": -12_000.0,
        "position_pnl": [["POS_001", -4_600.0], ["POS_002", -7_400.0]]
    }))
}

pub(super) fn stress_result() -> Result<Vec<Value>> {
    example_from_json::<crate::factor_model::StressResult>(json!({
        "total_pnl": -12_000.0,
        "position_pnl": [["POS_001", -4_600.0], ["POS_002", -7_400.0]],
        "stressed_decomposition": risk_decomposition([0.03, 0.03], [0.02, 0.02])?
    }))
}

/// Halving one position: every factor's variance contribution falls.
pub(super) fn what_if_result() -> Result<Vec<Value>> {
    let before = risk_decomposition([0.02, 0.02], [0.02, 0.02])?;
    let after = risk_decomposition([0.01, 0.01], [0.02, 0.02])?;
    example(&crate::factor_model::WhatIfResult {
        delta: crate::factor_model::factor_deltas(&before, &after)
            .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?,
        before,
        after,
    })
}
