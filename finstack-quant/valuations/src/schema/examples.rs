//! Canonical example payloads for the input, result and component artifacts.
//!
//! Conventions, catalog rows and metric metadata are read from the registries
//! compiled into the library; instrument payloads reuse each instrument's own
//! `example()`. Results a pricer would have to run to produce are literal JSON,
//! round-tripped through the contract type so a payload the type rejects cannot
//! be published.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::schema::{example, example_from_json};
use serde_json::{Value, json};

use crate::instruments::fixed_income::structured_credit;
use crate::market::conventions::ConventionRegistry;

fn date(year: i32, month: time::Month, day: u8) -> Result<Date> {
    Date::from_calendar_date(year, month, day).map_err(|error| {
        finstack_quant_core::Error::Internal(format!("build example date: {error}"))
    })
}

/// The instrument union's bond branch.
pub(super) fn instrument_json() -> Result<Vec<Value>> {
    example(&crate::instruments::json_loader::InstrumentJson::Bond(
        crate::instruments::fixed_income::bond::Bond::example()?,
    ))
}

/// One fixed coupon of a USD bond, discounted on the OIS curve.
pub(super) fn instrument_cashflow() -> Result<Vec<Value>> {
    example_from_json::<crate::instruments::cashflow_export::InstrumentCashflowEnvelope>(json!({
        "instrument_id": "US912828XG33",
        "currency": "USD",
        "model": "discounting",
        "as_of": "2025-01-15",
        "discount_curve_id": "USD-OIS",
        "flows": [{
            "date": "2025-07-15",
            "native_amount": {"amount": "21250", "currency": "USD"},
            "amount": 21_250.0,
            "currency": "USD",
            "kind": "fixed",
            "accrual_factor": 0.5,
            "accrual_start": "2025-01-15",
            "accrual_end": "2025-07-15",
            "accrual_day_count": "30_360",
            "accrual_notional": 1_000_000.0,
            "year_fraction": 0.4958904109589041,
            "rate": 0.0425,
            "discount_factor": 0.9789,
            "discount_curve_id": "USD-OIS",
            "native_pv": {"amount": "20801.625", "currency": "USD"},
            "pv": 20_801.625
        }],
        "recovery": [],
        "total_pv": 20_801.625,
        "reconciles_with_base_value": true
    }))
}

/// 95% historical VaR over a five-scenario P&L distribution.
pub(super) fn var_result() -> Result<Vec<Value>> {
    example(
        &crate::metrics::risk::var_calculator::VarResult::from_distribution(
            vec![-12_500.0, -4_200.0, 1_800.0, 3_100.0, 6_400.0],
            0.95,
        )?,
    )
}

/// The canonical composite with one rebalancing trade.
pub(super) fn composite_rebalance_result() -> Result<Vec<Value>> {
    example(&crate::instruments::composite::CompositeRebalanceResult {
        instrument: crate::instruments::composite::CompositeInstrument::example()?,
        trades: vec![crate::instruments::composite::CompositeTrade {
            instrument_id: "AAPL".into(),
            instrument_type: "equity".to_string(),
            quantity_delta: 25.0,
        }],
    })
}

/// One dated composite state with no look-through exposures.
pub(super) fn composite_history_row() -> Result<Vec<Value>> {
    example_from_json::<crate::instruments::composite::CompositeHistoryRow>(json!({
        "date": "2025-01-31",
        "value": {"amount": "1012500", "currency": "USD"},
        "cashflows": {"amount": "0", "currency": "USD"},
        "pnl": {"amount": "12500", "currency": "USD"},
        "period_return": 0.0125,
        "return_index": 101.25,
        "held_state_effective_date": "2025-01-02",
        "next_state_effective_date": null,
        "exposures": {"reporting_currency": "USD", "paths": [], "aggregates": []},
        "rebalance_trades": [],
        "pre_trade_value": {"amount": "1012500", "currency": "USD"},
        "post_trade_value": {"amount": "1012500", "currency": "USD"},
        "financing_transfer": {"amount": "0", "currency": "USD"}
    }))
}

pub(super) fn oas_result() -> Result<Vec<Value>> {
    example(&structured_credit::OasResult {
        oas: 0.0145,
        model_price: 99.25,
        market_price: 99.25,
        num_paths: 2_000,
        price_std_error: Some(0.04),
        residual: 0.0,
        physical_paths: 4_000,
        antithetic: true,
        compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
    })
}

/// The default OAS configuration: the values `OasConfig::default()` supplies
/// when a caller omits the configuration.
pub(super) fn oas_config() -> Result<Vec<Value>> {
    example(&structured_credit::OasConfig::default())
}

/// One CPR against two CDRs at one severity, inheriting the deal's recovery
/// lag: the grid behind the `scenario_table` example.
pub(super) fn scenario_grid() -> Result<Vec<Value>> {
    example_from_json::<structured_credit::ScenarioGrid>(json!({
        "cprs": [0.15],
        "cdrs": [0.02, 0.06],
        "severities": [0.4],
        "recovery_lag": null
    }))
}

/// A two-cell prepayment/default grid for one mezzanine tranche.
pub(super) fn scenario_table() -> Result<Vec<Value>> {
    example_from_json::<structured_credit::ScenarioTable>(json!({
        "tranche_id": "B",
        "currency": "USD",
        "affected_exposure": {
            "total_pool_balance": 100_000_000.0,
            "cpr_affected_fraction": 1.0,
            "cdr_affected_fraction": 1.0,
            "severity_affected_fraction": 1.0
        },
        "cells": [
            {"cpr": 0.15, "cdr": 0.02, "severity": 0.4, "price": 99.1, "wal": 5.8, "writedown": 0.0},
            {"cpr": 0.15, "cdr": 0.06, "severity": 0.4, "price": 93.4, "wal": 6.3, "writedown": 0.035}
        ]
    }))
}

pub(super) fn tranche_metrics() -> Result<Vec<Value>> {
    example_from_json::<structured_credit::TrancheMetrics>(json!({
        "tranche_id": "A",
        "currency": "USD",
        "pv": 248_750_000.0,
        "clean_price_pct": 99.5,
        "dirty_price_pct": 99.9,
        "accrued": 1_000_000.0,
        "factor": 1.0,
        "wal": 4.6,
        "ytm": 0.0612,
        "z_spread_bp": 142.0,
        "cs01": 108_500.0,
        "spread_duration": 4.36,
        "spread_convexity": 0.24,
        "effective_duration": 0.24,
        "effective_convexity": 0.001,
        "target_price_pct": 99.5,
        "dm_bp": 139.0,
        "metrics": {"dv01": 5_970.0, "default01": -41_200.0}
    }))
}

pub(super) fn borrowing_base_report() -> Result<Vec<Value>> {
    example(&structured_credit::BorrowingBaseReport {
        eligible_collateral: Money::from((120_000_000_i64, Currency::USD)),
        concentration_excess: Money::from((5_000_000_i64, Currency::USD)),
        borrowing_base: Money::from((97_750_000_i64, Currency::USD)),
    })
}

/// The first CME row of the listed-product catalog compiled into the library.
pub(super) fn listed_product_coverage() -> Result<Vec<Value>> {
    let rows = crate::market::listed::listed_product_catalog(Some(
        crate::market::listed::ListedExchange::Cme,
    ))?;
    let row = rows.first().ok_or_else(|| {
        finstack_quant_core::Error::Internal("listed product catalog has no CME row".to_string())
    })?;
    example(row)
}

/// A one-year ladder of a US dollar envelope.
pub(super) fn currency_ladder() -> Result<Vec<Value>> {
    example(&crate::instruments::cashflow_export::CurrencyLadder {
        currency: Currency::USD,
        rows: vec![crate::instruments::cashflow_export::CalendarYearLadderRow {
            year: 2025,
            non_principal: 21_250.0,
            principal: 0.0,
            pv: 20_801.625,
        }],
    })
}

/// The tranche solvers' units.
pub(super) fn tranche_solve_field_units() -> Result<Vec<Value>> {
    example(&crate::results::tranche_solve_field_units())
}

/// The units of a USD scenario table's cells.
pub(super) fn scenario_table_field_units() -> Result<Vec<Value>> {
    example(&crate::results::scenario_table_field_units(Currency::USD))
}

/// The units of a USD equity tranche's metrics.
pub(super) fn equity_metrics_field_units() -> Result<Vec<Value>> {
    example(&crate::results::equity_metrics_field_units(Currency::USD))
}

/// The units of a USD simulation's charted series.
pub(super) fn simulation_field_units() -> Result<Vec<Value>> {
    example(&crate::results::simulation_field_units(Currency::USD))
}

/// The unit of a tranche's CS01.
pub(super) fn metric_field_unit() -> Result<Vec<Value>> {
    let units = crate::results::tranche_metric_field_units(Currency::USD);
    let unit = units
        .iter()
        .find(|unit| unit.field == "cs01")
        .ok_or_else(|| {
            finstack_quant_core::Error::Internal("cs01 has no field unit".to_string())
        })?;
    example(unit)
}

/// The interpretation of a bucketed DV01 key.
pub(super) fn metric_metadata() -> Result<Vec<Value>> {
    let rows = crate::pricer::metric_metadata(&["bucketed_dv01::USD-OIS::10y".to_string()])?;
    let row = rows.first().ok_or_else(|| {
        finstack_quant_core::Error::Internal("metric metadata returned no row".to_string())
    })?;
    example(row)
}

pub(super) fn equity_metrics() -> Result<Vec<Value>> {
    example(&structured_credit::EquityMetrics {
        tranche_id: "EQ".to_string(),
        currency: Currency::USD,
        invested: 40_000_000.0,
        irr: Some(0.142),
        moic: Some(1.85),
        nav: Money::from((25_000_000_i64, Currency::USD)),
        nav_pct: Some(62.5),
        cash_on_cash: vec![
            (date(2025, time::Month::April, 15)?, Some(0.045)),
            (date(2025, time::Month::July, 15)?, Some(0.047)),
        ],
    })
}

/// Statistics of the canonical example CLO pool at its closing date.
pub(super) fn pool_stats() -> Result<Vec<Value>> {
    let deal = structured_credit::StructuredCredit::example()?;
    example(&structured_credit::calculate_pool_stats(
        &deal.pool,
        deal.closing_date,
    )?)
}

/// One reported quarterly horizon on the vanilla bond Z-spread basis.
pub(super) fn bond_breakeven_ladder() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::bond::pricing::quote_conversions::BondBreakevenLadder;
    example_from_json::<BondBreakevenLadder>(json!({
        "instrument_id": "USD-BOND",
        "as_of": "2025-01-15",
        "currency": "USD",
        "config": {"target": "z_spread", "mode": "linear"},
        "rows": [{"horizon":{"count": 3, "unit": "months"}, "carry": 10.0, "sensitivity": -2.0, "breakeven_bp": 5.0}]
    }))
}

/// A hundred shares at USD 200, repriced across relative spot shocks.
pub(super) fn risk_ladder() -> Result<Vec<Value>> {
    example_from_json::<crate::pricer::RiskLadder>(json!({
        "instrument_id": "EQUITY", "as_of": "2025-01-02", "currency": "USD",
        "shock_unit": "percent", "step": 0.1, "shock": [-5., 0., 5.],
        "spot": [190., 200., 210.], "pv": [19000., 20000., 21000.],
        "pnl": [-1000., 0., 1000.], "delta": [100., 100., 100.], "gamma": [0., 0., 0.]
    }))
}

/// The workout ladder of the example callable bond at 108 clean on a flat curve.
pub(super) fn bond_workout_ladder() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::bond::pricing::quote_conversions::BondWorkoutLadder;
    // Keep the published value exact across hosts with different math libraries.
    let value = serde_json::from_str::<BondWorkoutLadder>(include_str!(
        "published/bond_workout_ladder.json"
    ))
    .map_err(|e| {
        finstack_quant_core::Error::Internal(format!("bond_workout_ladder example: {e}"))
    })?;
    example(&value)
}

/// The basis of the example Treasury future on a flat curve.
pub(super) fn bond_future_basis() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::bond_future::{BondFuture, bond_future_basis};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date(2025, time::Month::July, 15)?;
    let curve = DiscountCurve::builder("USD-TREASURY")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.67)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    let market = MarketContext::new().insert(curve)?;
    example(&bond_future_basis(&BondFuture::example()?, &market, as_of)?)
}

/// The quote set of the example bond at 98.5 clean on a sloping curve.
pub(super) fn bond_quote_set() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::bond::pricing::quote_conversions::BondQuoteSet;
    // Keep the published value exact across hosts with different math libraries.
    let value = serde_json::from_str::<BondQuoteSet>(include_str!("published/bond_quote_set.json"))
        .map_err(|e| {
            finstack_quant_core::Error::Internal(format!("bond_quote_set example: {e}"))
        })?;
    example(&value)
}

/// A quote of each form: a price, a yield and a spread.
pub(super) fn bond_quote_input() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::BondQuoteInput;

    [
        BondQuoteInput::CleanPricePct(98.5),
        BondQuoteInput::Ytm(0.055),
        BondQuoteInput::ZSpread(0.012),
    ]
    .iter()
    .map(|input| Ok(example(input)?.remove(0)))
    .collect()
}

/// Report on the canonical example CLO pool at its closing date.
pub(super) fn pool_report() -> Result<Vec<Value>> {
    let deal = structured_credit::StructuredCredit::example()?;
    example(&structured_credit::pool_report(
        &deal.pool,
        deal.closing_date,
    )?)
}

/// The units of a USD pool report.
pub(super) fn pool_report_field_units() -> Result<Vec<Value>> {
    example(&crate::results::pool_report_field_units(Currency::USD))
}

/// One quarterly interest payment on a senior floating-rate tranche.
fn tranche_cashflows_value(tranche_id: &str) -> Value {
    let usd = |amount: &str| json!({"amount": amount, "currency": "USD"});
    json!({
        "tranche_id": tranche_id,
        "cashflows": [["2025-04-15", usd("3750000")]],
        "detailed_flows": [{
            "date": "2025-04-15",
            "reset_date": null,
            "amount": usd("3750000"),
            "kind": "floating",
            "accrual_factor": 0.25,
            "rate": 0.06
        }],
        "accrual_periods": [{
            "start": "2025-01-15",
            "end": "2025-04-15",
            "payment_date": "2025-04-15",
            "opening_balance": usd("250000000"),
            "coupon_rate": 0.06,
            "day_count": "act_360"
        }],
        "interest_flows": [["2025-04-15", usd("3750000")]],
        "principal_flows": [],
        "pik_flows": [],
        "deferred_flows": [],
        "writedown_flows": [],
        "final_balance": usd("250000000"),
        "total_interest": usd("3750000"),
        "total_principal": usd("0"),
        "total_pik": usd("0"),
        "total_deferred": usd("0"),
        "total_writedown": usd("0")
    })
}

pub(super) fn tranche_cashflows() -> Result<Vec<Value>> {
    example_from_json::<structured_credit::TrancheCashflows>(tranche_cashflows_value("A"))
}

/// Deal-level accounting with no reserve activity.
fn simulation_diagnostics_value() -> Value {
    let zero = json!({"amount": "0", "currency": "USD"});
    json!({
        "periods": [],
        "reserve_balance_path": [],
        "reserve_interest_paid": [],
        "draws_from_reserve": zero,
        "draws_from_principal": zero,
        "unfunded_draws": zero,
        "reserve_replenished": zero,
        "early_amortization_date": null,
        "tranche_draws": [],
        "first_breaches": []
    })
}

pub(super) fn simulation_diagnostics() -> Result<Vec<Value>> {
    example_from_json::<structured_credit::SimulationDiagnostics>(simulation_diagnostics_value())
}

/// Seasoned-pool account balances for `AssetPool::with_accounts`.
pub(super) fn pool_accounts() -> Result<Vec<Value>> {
    example(&structured_credit::PoolAccounts {
        cumulative_defaults: Some(Money::new(8_000_000.0, Currency::USD)?),
        collection_account: Some(Money::new(250_000.0, Currency::USD)?),
        ..structured_credit::PoolAccounts::default()
    })
}

/// The standard-constructor inputs of the canonical example CLO deal.
pub(super) fn standard_deal_params() -> Result<Vec<Value>> {
    let deal = structured_credit::StructuredCredit::example()?;
    example(&structured_credit::StandardDealParams {
        id: deal.id.clone(),
        pool: deal.pool.clone(),
        tranches: deal.tranches.clone(),
        closing_date: deal.closing_date,
        maturity: deal.maturity,
        discount_curve_id: deal.discount_curve_id.clone(),
        calendar_id: deal.calendar_id,
    })
}

/// The first family `standard_deal_families` lists.
pub(super) fn standard_deal_family() -> Result<Vec<Value>> {
    let families = structured_credit::standard_deal_families()?;
    example(&families[0])
}

/// One simulation run carrying the senior tranche's quarterly payment.
pub(super) fn simulation_run() -> Result<Vec<Value>> {
    example_from_json::<structured_credit::SimulationRun>(json!({
        "tranches": {"A": tranche_cashflows_value("A")},
        "diagnostics": simulation_diagnostics_value()
    }))
}

/// The market data the canonical bond needs to price.
pub(super) fn market_dependencies() -> Result<Vec<Value>> {
    use crate::instruments::Instrument;
    example(&crate::instruments::fixed_income::bond::Bond::example()?.market_dependencies()?)
}

/// A row in each regime of a convertible with a conversion price of 100.
pub(super) fn convertible_spot_ladder() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::convertible::{
        ConvertibleRegime, ConvertibleSpotLadder, ConvertibleSpotRow,
    };
    let row = |spot: f64, is_market_spot, price: f64, delta: f64, regime| ConvertibleSpotRow {
        spot,
        is_market_spot,
        price,
        delta: Some(delta),
        hedge_ratio: Some(delta / 10_000.0),
        regime: Some(regime),
        conversion_value: spot * 10_000.0,
        parity: spot / 100.0,
        conversion_premium: Some(price / (spot * 10_000.0) - 1.0),
        bond_floor: 818_730.75,
        pnl: price - 1_158_348.78,
        hedge_pnl: Some(7_368.0 * (100.0 - spot)),
        hedged_pnl: Some(price - 1_158_348.78 - 7_368.0 * (spot - 100.0)),
    };
    example(&ConvertibleSpotLadder {
        instrument_id: "CB-EXAMPLE".to_string(),
        as_of: date(2025, time::Month::January, 1)?,
        currency: finstack_quant_core::currency::Currency::USD,
        market_spot: 100.0,
        rows: vec![
            row(50.0, false, 874_656.14, 3_347.45, ConvertibleRegime::Busted),
            row(
                100.0,
                true,
                1_158_348.78,
                7_368.0,
                ConvertibleRegime::Balanced,
            ),
            row(
                150.0,
                false,
                1_571_793.63,
                8_921.0,
                ConvertibleRegime::EquitySensitive,
            ),
        ],
    })
}

pub(super) fn convertible_greeks() -> Result<Vec<Value>> {
    example(
        &crate::instruments::fixed_income::convertible::ConvertibleGreeks {
            price: 1_087.5,
            delta: 6.2,
            gamma: 0.045,
            vega: 3.1,
            theta: -0.08,
            rho: 1.9,
        },
    )
}

/// A facility and its residual, each with one quarterly payment.
pub(super) fn facility_projection() -> Result<Vec<Value>> {
    example_from_json::<crate::instruments::fixed_income::asset_backed_facility::FacilityProjection>(
        json!({
            "facility": tranche_cashflows_value("FACILITY"),
            "residual": tranche_cashflows_value("RESIDUAL"),
            "commitment_fees": [["2025-04-15", {"amount": "62500", "currency": "USD"}]],
            "draws": [],
            "diagnostics": simulation_diagnostics_value()
        }),
    )
}

pub(super) fn merton_mc_result() -> Result<Vec<Value>> {
    example_from_json::<crate::instruments::fixed_income::bond::pricing::merton_mc::MertonMcResult>(
        json!({
            "clean_price_pct": 94.8,
            "dirty_price_pct": 96.1,
            "expected_loss": 0.031,
            "path_pv_dispersion_fraction": 0.094,
            "expected_shortfall_95": 0.41,
            "average_pik_fraction": 0.22,
            "effective_spread_bp": 485.0,
            "path_statistics": {
                "default_rate": 0.058,
                "defaulted_paths": 580,
                "surviving_paths": 9420,
                "avg_default_time": 3.4,
                "avg_terminal_notional": 108.5,
                "avg_recovery_rate": 0.42,
                "pik_exercise_rate": 0.22,
                "pik_event_count": 22000,
                "eligible_coupon_event_count": 100000
            },
            "num_paths": 10_000,
            "num_simulated_paths": 10_000,
            "standard_error": 0.12
        }),
    )
}

/// A CDX.NA.IG 5Y protection-buyer trade.
pub(super) fn cds_trade_params() -> Result<Vec<Value>> {
    use crate::instruments::PayReceive;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(
        &crate::instruments::credit_derivatives::cds::CdsTradeParams {
            id: InstrumentId::new("CDX-IG-42"),
            notional: Money::from((10_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: date(2024, time::Month::March, 20)?,
            end: date(2029, time::Month::June, 20)?,
            recovery_rate: 0.40,
            discount_curve_id: CurveId::new("USD-OIS"),
            credit_curve_id: CurveId::new("CDX.NA.IG.HAZARD"),
        },
    )
}

/// A 5Y USD SOFR + 200bp quarterly floating-rate note.
pub(super) fn floating_bond_params() -> Result<Vec<Value>> {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(
        &crate::instruments::fixed_income::bond::FloatingBondParams {
            id: InstrumentId::new("FRN-001"),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: 200.into(),
            issue_date: date(2025, time::Month::January, 15)?,
            maturity: date(2030, time::Month::January, 15)?,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: CurveId::new("USD-OIS"),
        },
    )
}

/// A 3M EUR/USD forward on the pair's standard spot lag.
pub(super) fn fx_forward_trade_date_params() -> Result<Vec<Value>> {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(
        &crate::instruments::fx::fx_forward::FxForwardTradeDateParams {
            id: InstrumentId::new("EURUSD-FWD-3M"),
            base_currency: Currency::EUR,
            quote_currency: Currency::USD,
            trade_date: date(2025, time::Month::January, 15)?,
            tenor: Tenor::parse("3M")?,
            notional: Money::from((1_000_000_i64, Currency::EUR)),
            position: crate::instruments::Position::Long,
            contract_rate: 1.085,
            domestic_discount_curve_id: CurveId::new("USD-OIS"),
            foreign_discount_curve_id: CurveId::new("EUR-OIS"),
            base_calendar_id: "target2".to_string(),
            quote_calendar_id: "usny".to_string(),
            settlement_days: 2,
            business_day_convention:
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            preserve_business_eom: false,
        },
    )
}

/// A spot-start 6M EUR/USD swap, T+2 and Modified Following.
pub(super) fn fx_swap_trade_date_params() -> Result<Vec<Value>> {
    use finstack_quant_core::dates::{BusinessDayConvention, Tenor};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(&crate::instruments::fx::fx_swap::FxSwapTradeDateParams {
        id: InstrumentId::new("EURUSD-SWAP-6M"),
        base_currency: Currency::EUR,
        quote_currency: Currency::USD,
        trade_date: date(2025, time::Month::January, 15)?,
        far_tenor: Tenor::parse("6M")?,
        notional: Money::from((1_000_000_i64, Currency::EUR)),
        position: crate::instruments::Position::Long,
        near_rate: 1.08,
        far_rate: 1.09,
        domestic_discount_curve_id: CurveId::new("USD-OIS"),
        foreign_discount_curve_id: CurveId::new("EUR-OIS"),
        base_calendar_id: "target2".to_string(),
        quote_calendar_id: "usny".to_string(),
        settlement_days: 2,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        preserve_business_eom: false,
    })
}

/// A 3M USD/CNY NDF fixing two business days before maturity.
pub(super) fn ndf_trade_date_params() -> Result<Vec<Value>> {
    use finstack_quant_core::dates::{BusinessDayConvention, Tenor};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(&crate::instruments::fx::ndf::NdfTradeDateParams {
        id: InstrumentId::new("USDCNY-NDF-3M"),
        base_currency: Currency::CNY,
        settlement_currency: Currency::USD,
        trade_date: date(2025, time::Month::January, 15)?,
        tenor: Tenor::parse("3M")?,
        notional: Money::from((10_000_000_i64, Currency::CNY)),
        contract_rate: 7.25,
        quote_convention: crate::instruments::fx::NdfQuoteConvention::BasePerSettlement,
        domestic_discount_curve_id: CurveId::new("USD-OIS"),
        base_calendar_id: "weekends_only".to_string(),
        settlement_calendar_id: "usny".to_string(),
        settlement_days: 2,
        fixing_offset_days: 2,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        preserve_business_eom: false,
    })
}

/// A 6M EUR/USD call on forward delta, premium in USD.
pub(super) fn fx_option_params() -> Result<Vec<Value>> {
    use crate::instruments::fx::fx_option::FxDeltaConvention;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(&crate::instruments::fx::fx_option::FxOptionParams {
        spot_basis: crate::instruments::fx::FxSpotBasis::Cash,
        delivery: crate::instruments::fx::fx_option::FxOptionDelivery::cash_at_expiry(),
        id: InstrumentId::new("EURUSD-CALL-6M"),
        base_currency: Currency::EUR,
        quote_currency: Currency::USD,
        strike: 1.12,
        expiry: date(2025, time::Month::July, 15)?,
        notional: Money::from((1_000_000_i64, Currency::EUR)),
        domestic_discount_curve_id: CurveId::new("USD-OIS"),
        foreign_discount_curve_id: CurveId::new("EUR-OIS"),
        vol_surface_id: CurveId::new("EURUSD-VOL"),
        option_type: finstack_quant_models::types::OptionType::Call,
        delta_convention: FxDeltaConvention::new(Currency::USD),
    })
}

/// A June 2025 SPX 4500 call on 100 units, discounted on USD-OIS.
pub(super) fn equity_option_params() -> Result<Vec<Value>> {
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(
        &crate::instruments::equity::equity_option::EquityOptionParams {
            id: InstrumentId::new("SPX-CALL-4500"),
            ticker: "SPX".to_string(),
            strike: 4500.0,
            expiry: date(2025, time::Month::June, 20)?,
            quantity: 100.0,
            currency: Currency::USD,
            option_type: finstack_quant_models::types::OptionType::Call,
            discount_curve_id: CurveId::new("USD-OIS"),
        },
    )
}

/// A 5Y USD 3% cap on 3M SOFR, quarterly ACT/360.
pub(super) fn cap_floor_params() -> Result<Vec<Value>> {
    use crate::instruments::rates::cap_floor::RateOptionType;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    example(&crate::instruments::rates::cap_floor::CapFloorParams {
        id: InstrumentId::new("IRCAP-USD-5Y-3PCT"),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((10_000_000_i64, Currency::USD)),
        strike: 0.03,
        start_date: date(2024, time::Month::January, 3)?,
        maturity: date(2029, time::Month::January, 3)?,
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: CurveId::new("USD-OIS"),
        index_id: None,
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        vol_surface_id: CurveId::new("USD-CAPFLOOR-VOL"),
    })
}

/// A 5Y quarterly pay-10Y-CMS swap against a fixed 3% funding leg.
pub(super) fn cms_swap_schedule_params() -> Result<Vec<Value>> {
    use crate::instruments::PayReceive;
    use crate::instruments::rates::cms_swap::FundingLegSpec;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::types::{CurveId, IndexId, InstrumentId};
    example(
        &crate::instruments::rates::cms_swap::CmsSwapScheduleParams {
            id: InstrumentId::new("CMS10Y-USD-5Y"),
            start_date: date(2025, time::Month::March, 20)?,
            maturity: date(2030, time::Month::March, 20)?,
            cms_frequency: Tenor::quarterly(),
            cms_tenor: Tenor::parse("10Y")?,
            cms_spread_bp: rust_decimal::Decimal::ZERO,
            funding_leg: FundingLegSpec::Fixed {
                rate: rust_decimal::Decimal::new(3, 2),
                day_count: DayCount::Thirty360,
            },
            notional: Money::from((10_000_000_i64, Currency::USD)),
            day_count: DayCount::Act360,
            index_id: IndexId::new("USD-SOFR-OIS"),
            cms_fixing_index_id: None,
            side: PayReceive::Pay,
            discount_curve_id: CurveId::new("USD-OIS"),
            forward_curve_id: CurveId::new("USD-SOFR-OIS"),
            vol_surface_id: CurveId::new("USD-SWPNVOL"),
        },
    )
}

/// A 10NC2 payer Bermudan exercisable semi-annually after two years.
pub(super) fn bermudan_swaption_params() -> Result<Vec<Value>> {
    use crate::instruments::rates::swaption::BermudanSchedule;
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    let swap_end = date(2037, time::Month::January, 17)?;
    example(
        &crate::instruments::rates::swaption::BermudanSwaptionParams {
            id: InstrumentId::new("BERM-10NC2-USD"),
            option_type: finstack_quant_models::types::OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.03,
            underlying_start_date: date(2027, time::Month::January, 17)?,
            underlying_maturity: swap_end,
            exercise_schedule: BermudanSchedule::co_terminal(
                date(2029, time::Month::January, 17)?,
                swap_end,
                Tenor::semi_annual(),
            )?,
            discount_curve_id: CurveId::new("USD-OIS"),
            forward_curve_id: CurveId::new("USD-OIS"),
            vol_surface_id: CurveId::new("USD-SWPNVOL"),
        },
    )
}

/// A 5Y USD SOFR OIS payer at 4%.
pub(super) fn convention_swap_params() -> Result<Vec<Value>> {
    use crate::instruments::PayReceive;
    use finstack_quant_core::types::{CurveId, IndexId, InstrumentId};
    example(&crate::instruments::rates::irs::ConventionSwapParams {
        id: InstrumentId::new("USD-SOFR-OIS-5Y"),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        side: PayReceive::Pay,
        fixed_rate: 0.04,
        start_date: date(2025, time::Month::January, 13)?,
        maturity: date(2030, time::Month::January, 13)?,
        index_id: IndexId::new("USD-SOFR-OIS"),
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-SOFR-OIS"),
    })
}

pub(super) fn cds_index_params() -> Result<Vec<Value>> {
    example(
        &crate::instruments::credit_derivatives::cds_index::CdsIndexParams::cdx_na_ig(42, 1, 100.0),
    )
}

pub(super) fn cds_tranche_params() -> Result<Vec<Value>> {
    example(
        &crate::instruments::credit_derivatives::cds_tranche::CdsTrancheParams::gaussian_mezzanine_tranche(
            "CDX.NA.IG",
            42,
            Money::from((10_000_000_i64, Currency::USD)),
            date(2029, time::Month::June, 20)?,
            100.0,
        )?,
    )
}

/// Two independent names at a 10% default probability and 40% recovery.
pub(super) fn pool_loss_distribution() -> Result<Vec<Value>> {
    example(
        &crate::instruments::credit_derivatives::cds_tranche::PoolLossDistribution {
            losses: vec![0.0, 0.3, 0.6],
            probabilities: vec![0.81, 0.18, 0.01],
        },
    )
}

/// A 125-name pool under a Gaussian copula.
pub(super) fn pool_loss_params() -> Result<Vec<Value>> {
    example(
        &crate::instruments::credit_derivatives::cds_tranche::PoolLossParams {
            num_constituents: 125,
            default_probability: 0.01,
            recovery_rate: 0.4,
            correlation: 0.3,
            copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
        },
    )
}

/// U.S. Treasury T+1 secondary-market settlement with no ex-coupon period.
pub(super) fn bond_settlement_convention() -> Result<Vec<Value>> {
    example(
        &crate::instruments::fixed_income::bond::BondSettlementConvention {
            settlement_days: 1,
            settlement_calendar_id: Some("ficc_gsd".into()),
            ex_coupon_days: 0,
            ex_coupon_calendar_id: Some("usny".into()),
            ex_coupon_after_record: false,
        },
    )
}

/// A WTI crude contract priced in US dollars per barrel.
pub(super) fn commodity_underlying_params() -> Result<Vec<Value>> {
    example(
        &crate::instruments::commodity::CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ),
    )
}

/// 12% CPR, 3% CDR and a 40% recovery paid twelve months after default; the
/// six optional models are absent.
pub(super) fn credit_model_config() -> Result<Vec<Value>> {
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    example(&structured_credit::CreditModelConfig {
        prepayment_spec: PrepaymentModelSpec::constant_cpr(0.12)?,
        default_spec: DefaultModelSpec::constant_cdr(0.03)?,
        recovery_spec: RecoveryModelSpec::constant(0.4, 12)?,
        stochastic_prepay_spec: None,
        stochastic_default_spec: None,
        stochastic_recovery_spec: None,
        correlation_structure: None,
        factor_mean_reversion: None,
        delinquency: None,
        card: None,
    })
}

/// Two daily scenarios shifting one rate and one equity factor.
pub(super) fn market_history() -> Result<Vec<Value>> {
    use crate::metrics::risk::{MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType};

    let shifts = |rate: f64, equity: f64| {
        vec![
            RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: "USD-OIS".into(),
                    tenor_years: 5.0,
                    grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                },
                shift: rate,
            },
            RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "SPX".to_string(),
                },
                shift: equity,
            },
        ]
    };
    example(&MarketHistory {
        base_date: date(2025, time::Month::January, 15)?,
        scenarios: vec![
            MarketScenario::new(
                date(2025, time::Month::January, 14)?,
                shifts(0.0004, -0.012),
            ),
            MarketScenario::new(
                date(2025, time::Month::January, 13)?,
                shifts(-0.0002, 0.006),
            ),
        ],
    })
}

/// A one-week theta horizon, the two-scenario market history above, and a
/// step trace.
pub(super) fn price_extras() -> Result<Vec<Value>> {
    let history = market_history()?.into_iter().next().ok_or_else(|| {
        finstack_quant_core::Error::Internal("market history example is empty".to_string())
    })?;
    example_from_json::<crate::pricer::PriceExtras>(json!({
        "metric_pricing_overrides": {"theta_period": {"count": 1, "unit": "weeks"}},
        "market_history": history,
        "explain": true,
    }))
}

pub(super) fn rate_index_conventions() -> Result<Vec<Value>> {
    example(
        ConventionRegistry::try_global()?
            .require_rate_index(&finstack_quant_core::types::IndexId::new("USD-SOFR"))?,
    )
}

pub(super) fn cds_convention_spec() -> Result<Vec<Value>> {
    use crate::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    example(
        ConventionRegistry::try_global()?.resolve_cds(&CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        })?,
    )
}

pub(super) fn swaption_conventions() -> Result<Vec<Value>> {
    example(ConventionRegistry::try_global()?.require_swaption(
        &crate::market::conventions::ids::SwaptionConventionId::new("USD"),
    )?)
}

pub(super) fn inflation_swap_conventions() -> Result<Vec<Value>> {
    example(ConventionRegistry::try_global()?.require_inflation_swap(
        &crate::market::conventions::ids::InflationSwapConventionId::new("USD-CPI"),
    )?)
}

pub(super) fn xccy_conventions() -> Result<Vec<Value>> {
    example(ConventionRegistry::try_global()?.require_xccy(
        &crate::market::conventions::ids::XccyConventionId::new("EUR/USD-XCCY"),
    )?)
}

pub(super) fn ir_future_conventions() -> Result<Vec<Value>> {
    example(ConventionRegistry::try_global()?.require_ir_future(
        &crate::market::conventions::ids::IrFutureContractId::new("CME:SR3"),
    )?)
}

pub(super) fn mc_oas_solver_controls() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::mbs_passthrough::McOasSolverControls;
    example(&McOasSolverControls::new(-0.10, 0.20, 1e-9, 200, 1.0)?)
}

pub(super) fn convertible_iv_controls() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::convertible::IvControls;
    example(&IvControls::new(0.05, 2.0, 1e-10, 100, 1e-6)?)
}

pub(super) fn hazard_spread_controls() -> Result<Vec<Value>> {
    use crate::instruments::fixed_income::convertible::HazardSpreadControls;
    example(&HazardSpreadControls::new(-0.02, 0.50, 1e-10, 100, 1e-6)?)
}

pub(super) fn breakeven_cdr_config() -> Result<Vec<Value>> {
    example(&structured_credit::BreakevenCdrConfig {
        loss_threshold: Money::from((1_i64, Currency::USD)),
        min_cdr: 0.0,
        max_cdr: 0.50,
        tolerance: 1e-4,
        max_iterations: 64,
    })
}

pub(super) fn overnight_repo_params() -> Result<Vec<Value>> {
    use crate::instruments::rates::repo::{CollateralSpec, OvernightRepoParams};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
    use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};

    example(&OvernightRepoParams {
        id: InstrumentId::new("REPO-ON-001"),
        cash_amount: Money::from((10_000_000_i64, Currency::USD)),
        collateral: CollateralSpec::new("US912828XG33", 10_200_000.0, "UST_10Y_PRICE"),
        repo_rate: 0.0525,
        start_date: date(2025, time::Month::January, 15)?,
        haircut: 0.02,
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: CalendarId::new("usny"),
        discount_curve_id: CurveId::new("USD-OIS"),
    })
}

pub(super) fn term_repo_params() -> Result<Vec<Value>> {
    use crate::instruments::rates::repo::{CollateralSpec, TermRepoParams};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
    use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};

    example(&TermRepoParams {
        id: InstrumentId::new("REPO-TERM-001"),
        cash_amount: Money::from((10_000_000_i64, Currency::USD)),
        collateral: CollateralSpec::new("US912828XG33", 10_200_000.0, "UST_10Y_PRICE"),
        repo_rate: 0.0535,
        start_date: date(2025, time::Month::January, 15)?,
        maturity: date(2025, time::Month::April, 15)?,
        haircut: 0.02,
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: CalendarId::new("usny"),
        discount_curve_id: CurveId::new("USD-OIS"),
    })
}
