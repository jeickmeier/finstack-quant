//! Tabular exports for position values and portfolio metrics.

use crate::metrics::PortfolioMetrics;
use crate::valuation::PortfolioValuation;
use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_valuations::metrics::{MetricAggregation, MetricId, MetricUnit};

/// Export position values to a table envelope.
///
/// Columns produced:
/// `position_id`, `entity_id`, `value_native`, `value_base`, `currency_native`,
/// `currency_base`, `fx_rate` (base-currency units per native unit applied to
/// the row; null when the native currency is the base currency),
/// `fx_triangulated` (whether FX conversion used an intermediate currency;
/// null when no conversion took place), `risk_metrics_complete` (whether all
/// requested risk metrics succeeded), `risk_error` and `risk_error_kind`
/// (null on success), and `failed_metric` (null for success or a batch-wide
/// failure). The `withheld_metrics` and `inapplicable_metrics` columns are
/// JSON arrays of canonical metric keys in request order.
/// The instrument identifier can be re-joined by consumers if required.
///
/// # Arguments
///
/// * `valuation` - Portfolio valuation containing per-position monetary values.
///
/// # Returns
///
/// A [`Result`] wrapping the generated [`TableEnvelope`].
///
/// # Errors
///
/// Returns an error if the table envelope rejects the generated columns or
/// metadata.
///
/// # Examples
///
/// ```no_run
/// use finstack_quant_portfolio::dataframe::positions_to_table;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// # let valuation: finstack_quant_portfolio::valuation::PortfolioValuation = unimplemented!("Provide a valuation");
/// let table = positions_to_table(&valuation)?;
/// assert!(table.column("position_id").is_some());
/// # Ok(())
/// # }
/// ```
pub fn positions_to_table(valuation: &PortfolioValuation) -> Result<TableEnvelope> {
    let n = valuation.position_values.len();
    let mut position_ids: Vec<String> = Vec::with_capacity(n);
    let mut entity_ids: Vec<String> = Vec::with_capacity(n);
    let mut values_native: Vec<f64> = Vec::with_capacity(n);
    let mut values_base: Vec<f64> = Vec::with_capacity(n);
    let mut currencies_native: Vec<String> = Vec::with_capacity(n);
    let mut currencies_base: Vec<String> = Vec::with_capacity(n);
    let mut fx_rates: Vec<Option<f64>> = Vec::with_capacity(n);
    let mut fx_triangulated: Vec<Option<bool>> = Vec::with_capacity(n);
    let mut risk_metrics_complete: Vec<bool> = Vec::with_capacity(n);
    let mut risk_errors: Vec<Option<String>> = Vec::with_capacity(n);
    let mut risk_error_kinds = Vec::with_capacity(n);
    let mut failed_metrics = Vec::with_capacity(n);
    let mut withheld_metrics = Vec::with_capacity(n);
    let mut inapplicable_metrics = Vec::with_capacity(n);
    let metric_keys = |keys: &[MetricId]| {
        serde_json::to_string(keys)
            .map_err(|error| finstack_quant_core::Error::Validation(error.to_string()))
    };

    for (position_id, position_value) in &valuation.position_values {
        position_ids.push(position_id.to_string());
        entity_ids.push(position_value.entity_id.to_string());
        values_native.push(position_value.value_native.amount());
        values_base.push(position_value.value_base.amount());
        currencies_native.push(position_value.value_native.currency().to_string());
        currencies_base.push(position_value.value_base.currency().to_string());
        fx_rates.push(position_value.fx_rate);
        fx_triangulated.push(position_value.fx_triangulated);
        risk_metrics_complete.push(position_value.risk_metrics_complete);
        risk_errors.push(position_value.risk_error.clone());
        let failure = position_value
            .valuation_result
            .as_ref()
            .and_then(|result| result.metric_failure.as_deref());
        risk_error_kinds.push(failure.map(|f| f.cause.as_str().to_owned()));
        failed_metrics.push(failure.and_then(|f| f.metric_id.as_ref().map(ToString::to_string)));
        withheld_metrics.push(metric_keys(failure.map_or(&[], |f| &f.withheld_metrics))?);
        inapplicable_metrics.push(metric_keys(&position_value.inapplicable_metrics)?);
    }

    TableEnvelope::new(
        vec![
            TableColumn::new("position_id", TableColumnData::String(position_ids))
                .with_role(TableColumnRole::Dimension),
            TableColumn::new("entity_id", TableColumnData::String(entity_ids))
                .with_role(TableColumnRole::Dimension),
            TableColumn::new("value_native", TableColumnData::Float64(values_native))
                .with_role(TableColumnRole::Measure),
            TableColumn::new("value_base", TableColumnData::Float64(values_base))
                .with_role(TableColumnRole::Measure),
            TableColumn::new(
                "currency_native",
                TableColumnData::String(currencies_native),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new("currency_base", TableColumnData::String(currencies_base))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("fx_rate", TableColumnData::NullableFloat64(fx_rates))
                .with_role(TableColumnRole::Measure),
            TableColumn::new(
                "fx_triangulated",
                TableColumnData::NullableBoolean(fx_triangulated),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "risk_metrics_complete",
                TableColumnData::Boolean(risk_metrics_complete),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new("risk_error", TableColumnData::NullableString(risk_errors))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "risk_error_kind",
                TableColumnData::NullableString(risk_error_kinds),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "failed_metric",
                TableColumnData::NullableString(failed_metrics),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "withheld_metrics",
                TableColumnData::String(withheld_metrics),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "inapplicable_metrics",
                TableColumnData::String(inapplicable_metrics),
            )
            .with_role(TableColumnRole::Attribute),
        ],
        TableEnvelope::metadata_with_layout("long", "portfolio_positions"),
    )
}

/// Export metrics to a table envelope in long format.
///
/// Each row carries a metric ID, position ID, optional money currency,
/// value, unit and the owner declaration encoded as JSON when present.
///
/// # Arguments
///
/// * `metrics` - Aggregated and per-position portfolio metrics.
///
/// # Returns
///
/// A [`Result`] containing the generated [`TableEnvelope`].
///
/// # Errors
///
/// Returns an error if the table envelope rejects the generated columns or
/// metadata.
pub fn metrics_to_table(metrics: &PortfolioMetrics) -> Result<TableEnvelope> {
    let row_count: usize = metrics
        .by_position
        .values()
        .map(|pm| pm.metrics.len())
        .sum();
    let mut metric_ids: Vec<String> = Vec::with_capacity(row_count);
    let mut position_ids: Vec<String> = Vec::with_capacity(row_count);
    let mut currencies = Vec::with_capacity(row_count);
    let mut units = Vec::with_capacity(row_count);
    let mut aggregations = Vec::with_capacity(row_count);
    let mut shocks = Vec::with_capacity(row_count);
    let mut values: Vec<f64> = Vec::with_capacity(row_count);

    for (position_id, position_metrics) in &metrics.by_position {
        for (metric_id, value) in &position_metrics.metrics {
            metric_ids.push(metric_id.to_string());
            position_ids.push(position_id.to_string());
            let basis = position_metrics.metric_bases.get(metric_id);
            let unit = match basis.map(|b| b.aggregation) {
                Some(MetricAggregation::FactorQuantity) => "factor_quantity",
                Some(MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney) => {
                    "currency"
                }
                _ => position_metrics
                    .metric_conventions
                    .get(metric_id)
                    .map_or_else(|| metric_id.unit(), |c| c.unit)
                    .as_str(),
            };
            currencies.push(
                (unit == MetricUnit::Currency.as_str())
                    .then(|| position_metrics.currency.to_string()),
            );
            units.push(unit.to_string());
            aggregations.push(basis.map(|b| serde_label(&b.aggregation)).transpose()?);
            shocks.push(basis.map(|b| serde_label(&b.shock)).transpose()?);
            values.push(*value);
        }
    }

    TableEnvelope::new(
        vec![
            TableColumn::new("metric_id", TableColumnData::String(metric_ids))
                .with_role(TableColumnRole::Dimension),
            TableColumn::new("position_id", TableColumnData::String(position_ids))
                .with_role(TableColumnRole::Dimension),
            TableColumn::new("currency", TableColumnData::NullableString(currencies))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("value", TableColumnData::Float64(values))
                .with_role(TableColumnRole::Measure),
            TableColumn::new("unit", TableColumnData::String(units))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("aggregation", TableColumnData::NullableString(aggregations))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("shock", TableColumnData::NullableString(shocks))
                .with_role(TableColumnRole::Attribute),
        ],
        TableEnvelope::metadata_with_layout("long", "portfolio_metrics"),
    )
}

/// Export aggregated metrics to a table envelope.
///
/// One row per compatible basis and horizon, including labelled incomplete
/// groups. Only rows with `complete` set have an unambiguous key-only total.
/// The metric basis is split into its `aggregation` and `shock` labels;
/// missing holding identifiers are encoded as JSON. Currency is
/// present only for monetary groups. Counts identify degraded positions,
/// structurally inapplicable requests and non-finite observations.
///
/// # Arguments
///
/// * `metrics` - Portfolio metrics containing aggregate totals.
///
/// # Returns
///
/// A [`Result`] containing the generated [`TableEnvelope`].
///
/// # Errors
///
/// Returns an error if the table envelope rejects the generated columns or
/// metadata, or a count exceeds `u32::MAX`.
pub fn aggregated_metrics_to_table(metrics: &PortfolioMetrics) -> Result<TableEnvelope> {
    let count = |n: usize| -> Result<u32> {
        u32::try_from(n).map_err(|_| {
            finstack_quant_core::Error::Validation("count exceeds u32::MAX".to_string())
        })
    };
    let n = metrics.aggregated.len() + metrics.subtotals.values().map(Vec::len).sum::<usize>();
    let mut aggregations = Vec::with_capacity(n);
    let mut shocks = Vec::with_capacity(n);
    let mut currencies = Vec::with_capacity(n);
    let mut horizons = Vec::with_capacity(n);
    let mut missing = Vec::with_capacity(n);
    let mut complete = Vec::with_capacity(n);
    let degraded = count(metrics.degraded_positions.len())?;
    let mut metric_ids: Vec<String> = Vec::with_capacity(n);
    let mut totals: Vec<f64> = Vec::with_capacity(n);
    let mut inapplicable: Vec<u32> = Vec::with_capacity(n);
    let mut skipped: Vec<u32> = Vec::with_capacity(n);

    for (metric_id, agg_metric) in metrics.groups() {
        aggregations.push(serde_label(&agg_metric.basis.aggregation)?);
        shocks.push(serde_label(&agg_metric.basis.shock)?);
        currencies.push(agg_metric.currency.map(|currency| currency.to_string()));
        horizons.push(agg_metric.theta_period_days);
        missing.push(
            serde_json::to_string(&agg_metric.missing_positions)
                .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?,
        );
        complete.push(metrics.aggregated.contains_key(metric_id));
        metric_ids.push(metric_id.to_string());
        totals.push(agg_metric.total);
        inapplicable.push(count(
            metrics
                .inapplicable_positions
                .get(&metric_id.base())
                .map_or(0, Vec::len),
        )?);
        skipped.push(count(
            metrics
                .skipped_metrics
                .iter()
                .filter(|skip| skip.metric_id == metric_id.as_str())
                .count(),
        )?);
    }

    TableEnvelope::new(
        vec![
            TableColumn::new("metric_id", TableColumnData::String(metric_ids))
                .with_role(TableColumnRole::Dimension),
            TableColumn::new("total", TableColumnData::Float64(totals))
                .with_role(TableColumnRole::Measure),
            TableColumn::new(
                "positions_degraded",
                TableColumnData::UInt32(vec![degraded; n]),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "positions_inapplicable",
                TableColumnData::UInt32(inapplicable),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new("values_skipped", TableColumnData::UInt32(skipped))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("aggregation", TableColumnData::String(aggregations))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("shock", TableColumnData::String(shocks))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("currency", TableColumnData::NullableString(currencies))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new(
                "theta_period_days",
                TableColumnData::NullableFloat64(horizons),
            )
            .with_role(TableColumnRole::Attribute),
            TableColumn::new("missing_positions", TableColumnData::String(missing))
                .with_role(TableColumnRole::Attribute),
            TableColumn::new("complete", TableColumnData::Boolean(complete))
                .with_role(TableColumnRole::Attribute),
        ],
        TableEnvelope::metadata_with_layout("long", "portfolio_aggregated_metrics"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Portfolio;
    use crate::position::{Position, PositionUnit};
    use crate::test_utils::market_with_usd;
    use crate::types::Entity;
    use crate::valuation::value_portfolio;
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn test_positions_to_table() {
        let as_of = date!(2024 - 01 - 01);

        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(as_of)
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .build()
            .expect("test should succeed");

        let position = Position::new(
            "POS_001",
            "ENTITY_A",
            "DEP_1M",
            Arc::new(deposit),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed");

        let portfolio = Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENTITY_A"))
            .position(position)
            .build()
            .expect("test should succeed");

        let market = market_with_usd();
        let config = FinstackConfig::default();

        let valuation = value_portfolio(&portfolio, &market, &config, &Default::default())
            .expect("test should succeed");
        let table = positions_to_table(&valuation).expect("test should succeed");

        assert_eq!(table.row_count, 1);
        let column_names: Vec<_> = table.columns.iter().map(|col| col.name.as_str()).collect();
        assert_eq!(
            column_names,
            [
                "position_id",
                "entity_id",
                "value_native",
                "value_base",
                "currency_native",
                "currency_base",
                "fx_rate",
                "fx_triangulated",
                "risk_metrics_complete",
                "risk_error",
                "risk_error_kind",
                "failed_metric",
                "withheld_metrics",
                "inapplicable_metrics",
            ]
        );
        assert_eq!(
            table.column("fx_triangulated").map(|column| &column.data),
            Some(&TableColumnData::NullableBoolean(vec![None])),
        );
        assert_eq!(
            table
                .column("risk_metrics_complete")
                .map(|column| &column.data),
            Some(&TableColumnData::Boolean(vec![true])),
        );
    }
}
