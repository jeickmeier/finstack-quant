//! Corporate DCF evaluation engine and model-extraction helpers.

use super::types::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::{FinancialModelSpec, NodeValueType};
use finstack_quant_statements::{Error, Result};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::dcf_equity::{
    DiscountedCashFlow, EquityBridge, ForecastTiming, TerminalValueSpec,
};

/// Price a point-in-time corporate DCF on a verified evaluated statement run.
///
/// # Arguments
/// * `model` - The unchanged statement model, including its identified source snapshot.
/// * `results` - The precomputed statement run at the exact requested currency, cut and valuation date.
/// * `request` - The authored WACC, cashflow node, terminal basis and equity bridge.
///
/// # Errors
/// Rejects mismatched run provenance, missing or unavailable observations,
/// mixed currencies, incomplete selected periods, or invalid DCF assumptions.
pub fn evaluate_dcf_from_results(
    model: &FinancialModelSpec,
    results: &StatementResult,
    request: &CorporateDcfRequest,
) -> Result<CorporateValuationResult> {
    request.cut.check_result(model, results)?;
    request.inputs.validate()?;
    evaluate_dcf_from_results_impl(model, results, request)
}

/// Evaluate a statement model at its elected observation cutoff, then price its DCF.
///
/// # Arguments
/// * `model` - Statement model with a source snapshot and observation availability dates.
/// * `request` - The authored interest rate, currency, forecast and terminal terms.
/// * `market` - Market input for any capital-structure-linked statement nodes.
///   Omit when valuation only needs the statements and authored assumptions.
///
/// # Errors
/// Rejects missing source or cutoff evidence, an invalid capital structure,
/// a missing cash flow, a currency mismatch or invalid valuation assumptions.
pub fn evaluate_dcf(
    model: &FinancialModelSpec,
    request: &CorporateDcfRequest,
    market: Option<&MarketContext>,
) -> Result<CorporateValuationResult> {
    let results = request.cut.evaluate(model, market)?;
    evaluate_dcf_from_results(model, &results, request)
}

pub(super) fn evaluate_dcf_from_results_impl(
    model: &FinancialModelSpec,
    results: &StatementResult,
    request: &CorporateDcfRequest,
) -> Result<CorporateValuationResult> {
    let valuation_date = request.cut.as_of;
    let inputs = &request.inputs;
    let options = &request.options;
    let projection = &request.projection;
    let ufcf_node = inputs.ufcf_node.as_str();

    let currency = request.cut.currency;
    match results.node_value_types.get(ufcf_node) {
        Some(NodeValueType::Monetary {
            currency: node_currency,
        }) if *node_currency == currency => {}
        Some(NodeValueType::Monetary {
            currency: node_currency,
        }) => {
            return Err(finstack_quant_statements::Error::Eval(format!(
                "UFCF node '{ufcf_node}' uses {node_currency}, but the DCF model currency is \
                 {currency}"
            )));
        }
        _ => {
            return Err(finstack_quant_statements::Error::Eval(format!(
                "UFCF node '{ufcf_node}' must be monetary in {currency}; scalar statement \
                 nodes cannot be used as DCF cashflows"
            )));
        }
    }

    let mut flows = Vec::new();
    let mut flow_periods = Vec::new();
    let mut starts = Vec::new();
    for period in &model.periods {
        if period.is_actual() {
            continue;
        }
        let date = period.get_end() - time::Duration::days(1);
        if date <= valuation_date {
            continue;
        }
        let (node, start) = if period.get_start() < valuation_date {
            let node = projection.forward_remainder_node.as_deref().ok_or_else(|| {
                Error::invalid_input(format!(
                    "Period {} crosses the DCF valuation date and requires a modeled forward remainder", period.get_id()
                ))
            })?;
            if node == ufcf_node {
                return Err(Error::invalid_input(
                    "DCF forward remainder must name its own modeled amount",
                ));
            }
            (node, valuation_date)
        } else {
            (ufcf_node, period.get_start())
        };
        flows.push((
            date,
            monetary_node_money(results, node, &period.get_id(), currency)?,
        ));
        flow_periods.push(period.get_id());
        starts.push(start);
    }

    if flows.is_empty() {
        return Err(finstack_quant_statements::Error::Eval(format!(
            "No UFCF values found for node '{ufcf_node}' in forecast periods ending after the \
             valuation date {valuation_date}"
        )));
    }

    let terminal_value = resolve_exit_multiple_metric(
        model,
        results,
        inputs.terminal_value.clone(),
        options.exit_multiple_metric_node.as_deref(),
    )?;

    if let Some(ceiling) = projection.stable_growth_ceiling {
        if !ceiling.is_finite() {
            return Err(Error::invalid_input(
                "DCF stable-growth ceiling must be finite",
            ));
        }
        let stable = match terminal_value {
            TerminalValueSpec::GordonGrowth { stable_growth_rate }
            | TerminalValueSpec::HModel {
                stable_growth_rate, ..
            } => Some(stable_growth_rate),
            TerminalValueSpec::ExitMultiple { .. } => None,
        };
        if stable.is_some_and(|rate| rate > ceiling) {
            return Err(Error::invalid_input(format!(
                "DCF stable growth exceeds the elected ceiling ({ceiling})"
            )));
        }
    }

    let projection_end = flows.last().map(|(end, _)| *end).ok_or_else(|| {
        Error::eval("DCF requires a terminal horizon after at least one forecast receipt")
    })?;
    let annual_terminal_fcff = projection.normalized_fcff(
        model,
        results,
        &terminal_value,
        ufcf_node,
        currency,
        projection_end,
    )?;

    // Determine net debt from the latest balance-sheet period ending on or
    // before the valuation date. This keeps the equity bridge on the same
    // temporal anchor as discounted cashflows.
    let net_debt_period = model
        .periods
        .iter()
        .filter(|period| period.get_end() - time::Duration::days(1) <= valuation_date)
        .max_by_key(|period| period.get_end())
        .map(|period| period.get_id());
    // One EV-to-equity channel: an explicit bridge wins; otherwise a flat
    // net-debt override (debt only); otherwise debt and cash from the model.
    let equity_bridge = if let Some(bridge) = &options.equity_bridge {
        bridge.clone()
    } else if let Some(override_val) = inputs.net_debt_override {
        EquityBridge {
            total_debt: override_val,
            ..EquityBridge::default()
        }
    } else {
        equity_bridge_from_model(model, results, net_debt_period)?
    };

    let terminal_date = projection.terminal_date;
    let forecast_timing = if options.mid_year_convention {
        ForecastTiming::Midpoints {
            period_starts: starts,
        }
    } else {
        ForecastTiming::DatedReceipts
    };
    // The DCF pricer discounts every component (explicit flows, terminal
    // value, equity) at the WACC; it reads no market curve.
    let mut builder = DiscountedCashFlow::builder()
        .id(InstrumentId::new(format!("{}-DCF", model.id)))
        .currency(currency)
        .flows(flows)
        .wacc(inputs.wacc)
        .terminal_value(terminal_value)
        .equity_bridge(equity_bridge)
        .valuation_date(valuation_date)
        .forecast_timing(forecast_timing)
        .terminal_date(terminal_date)
        .normalized_annual_fcff_opt(annual_terminal_fcff)
        .attributes(Attributes::new());

    if let Some(shares) = options.shares_outstanding {
        builder = builder.shares_outstanding(shares);
    }
    if let Some(ref discounts) = options.valuation_discounts {
        builder = builder.valuation_discounts(discounts.clone());
    }

    let dcf = builder
        .build()
        .map_err(|e| finstack_quant_statements::Error::Eval(e.to_string()))?;

    let equity_value = dcf
        .value(&MarketContext::default(), valuation_date)
        .map_err(|e| finstack_quant_statements::Error::Eval(e.to_string()))?;

    let pv_explicit = dcf.calculate_pv_explicit_flows()?;
    let tv = dcf
        .calculate_terminal_value()
        .map_err(|e| finstack_quant_statements::Error::Eval(e.to_string()))?;
    let pv_terminal = dcf
        .discount_terminal_value(tv)
        .map_err(|e| finstack_quant_statements::Error::Eval(e.to_string()))?;
    let enterprise_value = pv_explicit + pv_terminal;
    let terminal_discount_years = dcf
        .terminal_discount_years()
        .map_err(|e| finstack_quant_statements::Error::Eval(e.to_string()))?;
    // Same expression per flow as `calculate_pv_explicit_flows`, so the
    // `present_value` column sums to `pv_explicit`.
    let periods = flow_periods
        .iter()
        .zip(&dcf.flows)
        .map(|(period_id, (date, amount))| {
            let discount_years = dcf.explicit_flow_discount_years(*date)?;
            let discount_factor = Compounding::ANNUAL.df_from_rate(dcf.wacc, discount_years)?;
            Ok(DcfPeriodRow {
                period_id: *period_id,
                date: *date,
                free_cash_flow: amount.amount(),
                discount_years,
                discount_factor,
                present_value: amount.amount() * discount_factor,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let implied_exit_multiple = match options.exit_multiple_metric_node.as_deref() {
        Some(node) => {
            let metric = exit_metric(model, results, node)?;
            Some(crate::analysis::units::finite_ratio(tv, metric.amount())?)
        }
        None => None,
    };
    let equity_val = equity_value.amount();
    let equity_value_per_share = dcf.equity_value_per_share(equity_val);
    let diluted_shares = dcf.diluted_shares(equity_val);
    let net_debt = dcf.equity_bridge.total_debt - dcf.equity_bridge.cash;
    let other_equity_claims = dcf.equity_bridge.preferred_equity
        + dcf.equity_bridge.minority_interest
        - dcf.equity_bridge.non_operating_assets
        - dcf
            .equity_bridge
            .other_adjustments
            .iter()
            .map(|(_, value)| value)
            .sum::<f64>();
    let valuation_discount = if options.valuation_discounts.is_some() {
        enterprise_value - net_debt - other_equity_claims - equity_val
    } else {
        0.0
    };

    Ok(CorporateValuationResult {
        equity_value,
        enterprise_value: Money::new(enterprise_value, currency)?,
        net_debt: Money::new(net_debt, currency)?,
        other_equity_claims: Money::new(other_equity_claims, currency)?,
        valuation_discount: Money::new(valuation_discount, currency)?,
        terminal_value_pv: Money::new(pv_terminal, currency)?,
        equity_value_per_share,
        diluted_shares,
        wacc: Some(dcf.wacc),
        periods,
        pv_explicit: Some(Money::new(pv_explicit, currency)?),
        terminal_value: Some(Money::new(tv, currency)?),
        terminal_discount_years: Some(terminal_discount_years),
        implied_exit_multiple,
        equity_bridge: Some(dcf.equity_bridge.clone()),
        dcf_instrument: Some(dcf),
    })
}

/// Extract currency from the model (assumes uniform currency).
///
/// Checks model metadata for a `"currency"` key (string ISO code) and
/// returns the parsed [`Currency`]. Returns an error if the key is
/// missing or not a string: we never silently default to USD because
/// that corrupts per-share and enterprise-value reporting for non-USD
/// models. Callers that want a USD default must set `meta["currency"]`
/// explicitly on the model.
pub(crate) fn extract_currency_from_model(model: &FinancialModelSpec) -> Result<Currency> {
    if let Some(currency_meta) = model.meta.get("currency") {
        if let Some(currency_str) = currency_meta.as_str() {
            return currency_str.parse::<Currency>().map_err(|_| {
                finstack_quant_statements::Error::Eval(format!(
                    "Invalid currency: {}",
                    currency_str
                ))
            });
        }
        return Err(finstack_quant_statements::Error::Eval(
            "Model metadata key 'currency' must be a string ISO currency code".into(),
        ));
    }

    Err(finstack_quant_statements::Error::Eval(format!(
        "Model '{}' is missing required metadata key 'currency'. \
         Set model.meta[\"currency\"] to an ISO currency code such as 'USD'.",
        model.id
    )))
}

/// Build the debt-and-cash equity bridge from the model's balance sheet.
///
/// Net Debt = Total Debt - Cash
///
/// This function attempts to find debt and cash nodes in the model results.
pub(super) fn equity_bridge_from_model(
    model: &FinancialModelSpec,
    results: &finstack_quant_statements::evaluator::StatementResult,
    balance_sheet_period: Option<finstack_quant_core::dates::PeriodId>,
) -> Result<EquityBridge> {
    // A future forecast balance cannot stand in for the opening balance sheet.
    let selected_period_id = balance_sheet_period.ok_or_else(|| finstack_quant_statements::Error::Eval(
        "No balance-sheet period ends on or before the valuation date; provide an opening balance or net_debt_override".into()
    ))?;

    let currency = extract_currency_from_model(model)?;
    let component = |names: [&str; 2]| -> Result<f64> {
        let node = names.into_iter().find(|name| results.get_cell(name, &selected_period_id).is_some())
            .ok_or_else(|| finstack_quant_statements::Error::Eval(format!(
                "Net debt requires '{}' or '{}' at period {}; provide the balance-sheet node or net_debt_override",
                names[0], names[1], selected_period_id
            )))?;
        monetary_node_value(results, node, &selected_period_id, currency)
    };
    let total_debt = component(["total_debt", "debt"])?;
    let cash = component(["cash", "cash_and_equivalents"])?;

    Ok(EquityBridge {
        total_debt,
        cash,
        ..EquityBridge::default()
    })
}

/// Replace an exit-multiple `terminal_metric` with the last forecast
/// period's statement node when `metric_node` is set.
///
/// Without a metric node the spec's own `terminal_metric` is used, and it must
/// be positive and finite: a zero placeholder would silently price a zero
/// terminal value.
pub(super) fn resolve_exit_multiple_metric(
    model: &FinancialModelSpec,
    results: &StatementResult,
    terminal_value: TerminalValueSpec,
    metric_node: Option<&str>,
) -> Result<TerminalValueSpec> {
    let Some(node) = metric_node else {
        if let TerminalValueSpec::ExitMultiple {
            terminal_metric, ..
        } = terminal_value
            && !terminal_metric.is_some_and(|metric| metric.is_finite() && metric > 0.0)
        {
            return Err(finstack_quant_statements::Error::InvalidInput(format!(
                "exit-multiple terminal_metric must be positive and finite unless \
                     exit_multiple_metric_node supplies it (got {terminal_metric:?})"
            )));
        }
        return Ok(terminal_value);
    };
    let TerminalValueSpec::ExitMultiple { multiple, .. } = terminal_value else {
        return Ok(terminal_value);
    };
    let metric = exit_metric(model, results, node)?;
    Ok(TerminalValueSpec::ExitMultiple {
        terminal_metric: Some(metric.amount()),
        multiple,
    })
}

/// Trailing-year sum of `node` ending at the model's last forecast boundary.
fn exit_metric(model: &FinancialModelSpec, results: &StatementResult, node: &str) -> Result<Money> {
    let Some(last_forecast) = model.periods.iter().rfind(|period| !period.is_actual()) else {
        return Err(finstack_quant_statements::Error::Eval(
            "Exit-multiple metric node requires a forecast period".into(),
        ));
    };
    let currency = extract_currency_from_model(model)?;
    trailing_year_metric(model, results, node, last_forecast.get_end(), currency)
}

pub(crate) fn trailing_year_metric(
    model: &FinancialModelSpec,
    results: &StatementResult,
    node: &str,
    end: Date,
    currency: Currency,
) -> Result<Money> {
    let year = end.year() - 1;
    let start = Date::from_calendar_date(year, end.month(), end.day())
        .or_else(|_| Date::from_calendar_date(year, end.month(), 28))
        .map_err(|_| {
            finstack_quant_statements::Error::Eval("Trailing-year date is out of range".into())
        })?;
    let incomplete = || {
        finstack_quant_statements::Error::Eval(format!(
            "Terminal metric '{node}' requires complete contiguous history from {start} to {end}"
        ))
    };
    let mut cursor = end;
    let mut metric = Money::zero(currency);
    for period in model
        .periods
        .iter()
        .rev()
        .filter(|period| period.get_end() <= end)
    {
        if cursor == start {
            break;
        }
        if period.get_end() != cursor
            || period.get_start() < start
            || period.get_start() >= period.get_end()
        {
            return Err(incomplete());
        }
        metric = metric.checked_add(monetary_node_money(
            results,
            node,
            &period.get_id(),
            currency,
        )?)?;
        cursor = period.get_start();
    }
    if cursor != start {
        return Err(incomplete());
    }
    Ok(metric)
}

/// Read a monetary statement node without discarding its currency.
pub(crate) fn monetary_node_value(
    results: &StatementResult,
    node: &str,
    period: &finstack_quant_core::dates::PeriodId,
    currency: Currency,
) -> Result<f64> {
    monetary_node_money(results, node, period, currency).map(|amount| amount.amount())
}

pub(crate) fn monetary_node_money(
    results: &StatementResult,
    node: &str,
    period: &PeriodId,
    currency: Currency,
) -> Result<Money> {
    let amount = match crate::cell_amount(results, node, period) {
        Ok(value) => value.as_money().ok_or_else(|| {
            finstack_quant_statements::Error::Eval(format!(
                "Node '{node}' at {period} must be monetary in {currency}"
            ))
        })?,
        Err(gap) => {
            return Err(finstack_quant_statements::Error::Eval(format!(
                "Node '{node}' at {period} must be monetary in {currency}; the cell {gap}"
            )));
        }
    };
    if amount.currency() != currency || !amount.amount().is_finite() {
        return Err(finstack_quant_statements::Error::Eval(format!(
            "Node '{node}' at {period} must be finite monetary data in {currency}, got {}",
            amount.currency()
        )));
    }
    Ok(amount)
}
