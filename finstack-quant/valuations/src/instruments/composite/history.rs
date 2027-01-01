//! Dated-market engine for composite value, P&L, returns, and rebalancing.
//!
//! [`history`] and [`history_from_spec`] value a resolved composite on each strictly
//! increasing observation. Warmup snapshots feed dynamic weighting only. A
//! scheduled rebalance is close-effective: the emitted row still uses the
//! holdings that entered the close, and the next interval opens at the
//! post-trade financed value.
//!
//! Period return is `pnl / capital` for one composite unit. The chained
//! `return_index` starts at `100` on the first output row.
use super::{CompositeInstrument, CompositeMarketObservation, CompositeSpec, CompositeTrade};
use super::{IntervalCashflowContext, cashflows_between, validate_history};
use crate::instruments::{Instrument, PricingOptions};
use crate::metrics::MetricId;
use crate::results::composite::CompositeExposureReport;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// One dated output row from composite [`history`].
///
/// The first output row reports `cashflows = 0`, `pnl = 0`,
/// `period_return = 0`, and `return_index = 100`. Later rows use
/// `period_return = pnl / capital` and chain
/// `return_index *= 1 + period_return`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeHistoryRow {
    /// Market observation date of this close.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Composite value before any close-of-period rebalance, in reporting currency.
    pub value: Money,
    /// Signed primitive cashflows on `(previous_date, date]`; zero on the first row.
    pub cashflows: Money,
    /// `Δvalue + cashflows` versus the prior interval's financed opening value;
    /// zero on the first row.
    pub pnl: Money,
    /// `pnl / capital` for one composite unit; zero on the first row.
    pub period_return: f64,
    /// Chained total-return index, initialized to `100` on the first row.
    pub return_index: f64,
    /// Effective date of quantities held into this close.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub held_state_effective_date: Date,
    /// New state date made effective for the next interval, when rebalanced.
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub next_state_effective_date: Option<Date>,
    /// Primitive path, net, and gross exposures under the held (pre-rebalance) state.
    pub exposures: CompositeExposureReport,
    /// Primitive quantity deltas emitted by a close-of-period rebalance.
    pub rebalance_trades: Vec<CompositeTrade>,
    /// Portfolio mark immediately before close-of-period rebalance trades.
    pub pre_trade_value: Money,
    /// Portfolio mark immediately after close-of-period rebalance trades.
    pub post_trade_value: Money,
    /// External financing transfer required at the close (`post_trade_value - pre_trade_value`).
    pub financing_transfer: Money,
}

/// Export composite observation rows as a column-ordered history table.
///
/// Dates are ISO calendar strings. Monetary columns expose numeric amounts in
/// each row's currency. A missing next-state date is null.
///
/// # Arguments
///
/// * `rows` - Observations in the desired output order, typically ascending
///   date order from [`history`] or [`history_from_spec`].
///
/// # Errors
///
/// Returns a validation error if a trade count is outside the signed 64-bit
/// range or the export table rejects its columns.
pub fn history_to_table(rows: &[CompositeHistoryRow]) -> Result<TableEnvelope> {
    let trade_counts = rows
        .iter()
        .map(|row| {
            i64::try_from(row.rebalance_trades.len())
                .map(Some)
                .map_err(|error| {
                    Error::Validation(format!("rebalance trade count is out of range: {error}"))
                })
        })
        .collect::<Result<_>>()?;
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "date",
                TableColumnData::NullableString(
                    rows.iter().map(|row| Some(row.date.to_string())).collect(),
                ),
            ),
            TableColumn::new(
                "value",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| Some(row.value.amount())).collect(),
                ),
            ),
            TableColumn::new(
                "cashflows",
                TableColumnData::NullableFloat64(
                    rows.iter()
                        .map(|row| Some(row.cashflows.amount()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "pnl",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| Some(row.pnl.amount())).collect(),
                ),
            ),
            TableColumn::new(
                "currency",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| Some(row.value.currency().to_string()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "period_return",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| Some(row.period_return)).collect(),
                ),
            ),
            TableColumn::new(
                "return_index",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| Some(row.return_index)).collect(),
                ),
            ),
            TableColumn::new(
                "held_state_effective_date",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| Some(row.held_state_effective_date.to_string()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "next_state_effective_date",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| row.next_state_effective_date.map(|date| date.to_string()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "rebalance_trade_count",
                TableColumnData::NullableInt64(trade_counts),
            ),
            TableColumn::new(
                "pre_trade_value",
                TableColumnData::NullableFloat64(
                    rows.iter()
                        .map(|row| Some(row.pre_trade_value.amount()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "post_trade_value",
                TableColumnData::NullableFloat64(
                    rows.iter()
                        .map(|row| Some(row.post_trade_value.amount()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "financing_transfer",
                TableColumnData::NullableFloat64(
                    rows.iter()
                        .map(|row| Some(row.financing_transfer.amount()))
                        .collect(),
                ),
            ),
        ],
        Default::default(),
    )
}

/// Initialize a specification and run it over dated market snapshots.
///
/// Warmup observations are visible to dynamic weighting but are not emitted
/// as history rows. The initial state is resolved on the first output
/// observation using only warmup data and that observation.
///
/// # Arguments
///
/// * `spec` - Unresolved composite specification initialized from warmup
///   plus the first output observation.
/// * `warmup` - Strictly increasing complete snapshots whose last date
///   precedes the first output observation; used only for weighting
///   inputs.
/// * `observations` - Non-empty strictly increasing complete snapshots
///   that become output rows.
/// * `metrics` - Additive primitive risk metrics included in each
///   exposure report; an empty slice reports value only.
/// * `options` - Pricing options for every exposure report and every
///   initialize/rebalance that prices legs, as for
///   the host `price_instrument` entry points; quote-recalibrated metrics such
///   as `cs01` need a recalibration provider. Its caches are shared across all
///   observations of the run.
///
/// # Errors
///
/// Returns an error for empty or unordered observations, overlapping warmup
/// dates, initialization failures, missing market data, or history failures.
pub fn history_from_spec(
    spec: &CompositeSpec,
    warmup: &[CompositeMarketObservation],
    observations: &[CompositeMarketObservation],
    metrics: &[MetricId],
    options: PricingOptions,
) -> Result<Vec<CompositeHistoryRow>> {
    validate_output_history(warmup, observations)?;
    let first = observations.first().ok_or_else(|| {
        Error::Validation("composite history requires at least one observation".to_string())
    })?;
    let first_market = first.restore()?;
    let mut initial_history = warmup.to_vec();
    initial_history.push(first.clone());
    let initial = spec
        .initialize(&first_market, first.date, &initial_history, options.clone())?
        .instrument;
    history_with_warmup(&initial, warmup, observations, metrics, options)
}

/// Run an already-resolved composite over dated market snapshots.
///
/// The initial state's `effective_date` must be on or before the first
/// observation. Scheduled rebalances after that date are applied
/// close-effectively.
///
/// # Arguments
///
/// * `initial` - Resolved quantities held from the first observation
///   until a later scheduled or explicit rebalance.
/// * `observations` - Non-empty strictly increasing complete market
///   snapshots that become output rows.
/// * `metrics` - Additive primitive risk metrics included in each
///   exposure report; an empty slice reports value only.
/// * `options` - Pricing options for every exposure report and every
///   initialize/rebalance that prices legs, as for
///   the host `price_instrument` entry points; quote-recalibrated metrics such
///   as `cs01` need a recalibration provider. Its caches are shared across all
///   observations of the run.
///
/// # Errors
///
/// Returns an error for invalid state, empty or unordered observations,
/// missing market data, valuation failures, or rebalance failures.
pub fn history(
    initial: &CompositeInstrument,
    observations: &[CompositeMarketObservation],
    metrics: &[MetricId],
    options: PricingOptions,
) -> Result<Vec<CompositeHistoryRow>> {
    history_with_warmup(initial, &[], observations, metrics, options)
}

fn history_with_warmup(
    initial: &CompositeInstrument,
    warmup: &[CompositeMarketObservation],
    observations: &[CompositeMarketObservation],
    metrics: &[MetricId],
    options: PricingOptions,
) -> Result<Vec<CompositeHistoryRow>> {
    validate_output_history(warmup, observations)?;
    initial.validate_for_pricing()?;
    let first = observations.first().ok_or_else(|| {
        Error::Validation("composite history requires at least one observation".to_string())
    })?;
    if initial.state.effective_date > first.date {
        return Err(Error::Validation(
            "initial composite state is effective after the first history observation".to_string(),
        ));
    }

    let mut state = initial.clone();
    let mut rows = Vec::with_capacity(observations.len());
    let mut available_history = warmup.to_vec();
    let mut previous_value = None::<f64>;
    let mut previous_date = None::<Date>;
    let mut previous_market = None::<finstack_quant_core::market_data::context::MarketContext>;
    let mut return_index = 100.0;

    for observation in observations {
        available_history.push(observation.clone());
        let market = observation.restore()?;
        let held_state_effective_date = state.state.effective_date;
        let (value, exposures) = state.value_and_primitive_exposures(
            &market,
            observation.date,
            metrics,
            options.clone(),
        )?;
        let cashflows = match (previous_date, previous_market.as_ref()) {
            (Some(start), Some(start_market)) => {
                let ctx = IntervalCashflowContext {
                    reporting_currency: state.spec.reporting_currency,
                    start_market,
                    end_observation: observation,
                    end_market: &market,
                    start,
                    end: observation.date,
                };
                composite_cashflows_between(&state, &ctx)?
            }
            _ => 0.0,
        };
        let pnl = previous_value.map_or(0.0, |previous| value.amount() - previous + cashflows);
        let period_return = if previous_value.is_some() {
            pnl / state.spec.capital.amount()
        } else {
            0.0
        };
        if !period_return.is_finite() {
            return Err(Error::Validation(
                "composite history produced a non-finite period return".to_string(),
            ));
        }
        if previous_value.is_some() {
            let growth = 1.0 + period_return;
            if !growth.is_finite() || growth <= 0.0 {
                return Err(Error::Validation(format!(
                    "composite history produced non-positive total-return growth factor (1 + period_return = {growth}) on {}",
                    observation.date
                )));
            }
            return_index *= growth;
        }

        let mut rebalance_trades = Vec::new();
        let mut next_state_effective_date = None;
        let mut financed_close_value = value.amount();
        if rebalance_due(&state, observation.date)? {
            let result = state.rebalance(
                &market,
                observation.date,
                &available_history,
                options.clone(),
            )?;
            rebalance_trades = result.trades;
            next_state_effective_date = Some(observation.date);
            state = result.instrument;
            // Reset the next interval's opening value to the post-trade
            // portfolio at this same close. The difference from the
            // pre-trade value is external financing, not investment P&L.
            financed_close_value = state
                .value_with_options(&market, observation.date, options.clone())?
                .amount();
        }

        let pre_trade_value = value;
        let post_trade_value =
            Money::from_model_value(financed_close_value, initial.spec.reporting_currency)?;
        let financing_transfer = Money::from_model_value(
            financed_close_value - value.amount(),
            initial.spec.reporting_currency,
        )?;
        rows.push(CompositeHistoryRow {
            date: observation.date,
            value,
            cashflows: Money::from_model_value(cashflows, initial.spec.reporting_currency)?,
            pnl: Money::from_model_value(pnl, initial.spec.reporting_currency)?,
            period_return,
            return_index,
            held_state_effective_date,
            next_state_effective_date,
            exposures,
            rebalance_trades,
            pre_trade_value,
            post_trade_value,
            financing_transfer,
        });
        previous_value = Some(financed_close_value);
        previous_date = Some(observation.date);
        previous_market = Some(market);
    }
    Ok(rows)
}

fn validate_output_history(
    warmup: &[CompositeMarketObservation],
    observations: &[CompositeMarketObservation],
) -> Result<()> {
    validate_history(warmup, None)?;
    validate_history(observations, None)?;
    if let (Some(warmup_last), Some(first)) = (warmup.last(), observations.first())
        && warmup_last.date >= first.date
    {
        return Err(Error::Validation(
            "composite warmup observations must precede output observations".to_string(),
        ));
    }
    Ok(())
}

fn rebalance_due(instrument: &CompositeInstrument, date: Date) -> Result<bool> {
    let scheduled = instrument.spec.rebalance_rule.dates_through(date)?;
    if let Some(missed) = scheduled
        .iter()
        .copied()
        .find(|&s| s > instrument.state.effective_date && s < date)
    {
        return Err(Error::Validation(format!(
            "composite history missed scheduled rebalance date {missed} before observation {date}"
        )));
    }
    Ok(scheduled
        .into_iter()
        .any(|s| s == date && s > instrument.state.effective_date))
}

fn composite_cashflows_between(
    instrument: &CompositeInstrument,
    ctx: &IntervalCashflowContext<'_>,
) -> Result<f64> {
    let primitives = instrument.flatten_primitives()?;
    let amounts = primitives
        .iter()
        .map(|primitive| {
            let primitive_instrument = primitive.instrument.as_deref().ok_or_else(|| {
                Error::Internal("primitive exposure lost its runtime instrument".to_string())
            })?;
            cashflows_between(primitive_instrument, primitive.quantity, ctx)
        })
        .collect::<Result<Vec<_>>>()?;
    neumaier_sum(amounts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::composite::{CompositeLegSpec, RebalanceRule, WeightingMethod};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::expr::{BinOp, Expr, UnaryOp};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;
    use indexmap::IndexMap;
    use time::macros::date;

    #[test]
    fn fixed_history_chains_returns_without_rebalancing() -> Result<()> {
        let initial = CompositeInstrument::example()?;
        let observations = vec![
            CompositeMarketObservation::new(date!(2025 - 01 - 01), &MarketContext::new())?,
            CompositeMarketObservation::new(date!(2025 - 01 - 02), &MarketContext::new())?
                .with_confirmed_zero_cashflows_for(["COMPOSITE-LONG", "COMPOSITE-SHORT"]),
        ];
        let rows = history(&initial, &observations, &[], PricingOptions::default())?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].return_index, 100.0);
        assert_eq!(rows[1].pnl.amount(), 0.0);
        assert!(rows[1].rebalance_trades.is_empty());
        Ok(())
    }

    #[test]
    fn history_rejects_missing_settled_cash_for_no_residual_legs() -> Result<()> {
        let initial = CompositeInstrument::example()?;
        let observations = vec![
            CompositeMarketObservation::new(date!(2025 - 01 - 01), &MarketContext::new())?,
            CompositeMarketObservation::new(date!(2025 - 01 - 02), &MarketContext::new())?,
        ];
        let err = history(&initial, &observations, &[], PricingOptions::default())
            .expect_err("NoResidual equity legs without confirmed settled cash must fail");
        assert!(err.to_string().contains("NoResidual"), "{err}");
        Ok(())
    }

    #[test]
    fn history_matches_record_24_cross_currency_coupon_and_rebalance_check() -> Result<()> {
        use super::super::CompositeSettledCashflow;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use std::sync::Arc;

        // Independent numerical check from VALUATIONS-EQUITY-AND-COMPOSITION-24:
        // USD 1,000 fixed capital; opens at 170 (1.0 * EUR 100 @ 1.20 = 120 + 1.0 * USD 50 = 50);
        // close 2 (rebalance date): old holdings worth 187.20 (1.0 * EUR 106 @ 1.20 = 127.20 + 1.0 * USD 60 = 60)
        // and receive EUR 8.00 coupon settled mid-interval at FX 1.15 -> USD 9.20.
        // First interval P&L = 187.20 - 170 + 9.20 = 26.40; return = 0.0264; index = 102.64.
        // Rebalance sets new close value to 21.60 (0.5 * 127.20 - 0.7 * 60 = 63.60 - 42.00 = 21.60),
        // signed financing transfer = 21.60 - 187.20 = -165.60.
        // Close 3: EUR leg 111 @ 1.20 = 133.20 (0.5 -> 66.60), USD leg 60.50 (-0.7 -> -42.35),
        // total value = 24.25, zero settled cash -> P&L = 2.65, return = 0.00265,
        // final index = 100 * 1.0264 * 1.00265 = 102.911996.
        let legs = vec![
            CompositeLegSpec::new(
                "EUR-LEG",
                crate::instruments::json_loader::InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "EUR-LEG",
                        "EUR-LEG",
                        Currency::EUR,
                        1.0,
                        "EUR-OIS",
                    )
                    .with_quantity(1.0)
                    .with_spot_id("EUR-PX"),
                ),
                1.0,
            ),
            CompositeLegSpec::new(
                "USD-LEG",
                crate::instruments::json_loader::InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "USD-LEG",
                        "USD-LEG",
                        Currency::USD,
                        1.0,
                        "USD-OIS",
                    )
                    .with_quantity(1.0)
                    .with_spot_id("USD-PX"),
                ),
                1.0,
            ),
        ];
        let spec = CompositeSpec::new(
            "RECORD-24-CHECK",
            Currency::USD,
            Money::from((1_000_i64, Currency::USD)),
            legs,
            WeightingMethod::UserDefined {
                required_metrics: Vec::new(),
                quantity_expressions: IndexMap::from([
                    ("EUR-LEG".to_string(), Expr::literal(0.5)),
                    ("USD-LEG".to_string(), Expr::literal(-0.7)),
                ]),
                annualization_factor: 252.0,
            },
            RebalanceRule::Dates {
                dates: vec![date!(2025 - 02 - 01)],
            },
        );
        let initial = CompositeInstrument {
            spec,
            state: super::super::CompositeState {
                effective_date: date!(2025 - 01 - 01),
                resolved_legs: vec![
                    crate::results::composite::ResolvedCompositeLeg {
                        instrument_id: "EUR-LEG".into(),
                        quantity: 1.0,
                    },
                    crate::results::composite::ResolvedCompositeLeg {
                        instrument_id: "USD-LEG".into(),
                        quantity: 1.0,
                    },
                ],
                weighting_inputs: IndexMap::new(),
            },
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
        };

        let make_market = |eur_px: f64, usd_px: f64, eur_usd: f64| -> Result<MarketContext> {
            let provider = Arc::new(SimpleFxProvider::new());
            provider.set_quotes(&[(Currency::EUR, Currency::USD, eur_usd)])?;
            Ok(MarketContext::new()
                .insert_fx(FxMatrix::new(provider, Some(Currency::USD)))
                .insert_price("EUR-PX", MarketScalar::unitless(eur_px)?)
                .insert_price("USD-PX", MarketScalar::unitless(usd_px)?))
        };

        let obs1 = CompositeMarketObservation::new(
            date!(2025 - 01 - 01),
            &make_market(100.0, 50.0, 1.20)?,
        )?;
        let obs2 = CompositeMarketObservation::new(
            date!(2025 - 02 - 01),
            &make_market(106.0, 60.0, 1.20)?,
        )?
        .with_settled_cashflows(
            "EUR-LEG",
            vec![
                CompositeSettledCashflow::new(
                    date!(2025 - 01 - 15),
                    Money::from((8_i64, Currency::EUR)),
                )
                .with_fx_rate(1.15),
            ],
        )
        .with_confirmed_zero_cashflows("USD-LEG");
        let obs3 = CompositeMarketObservation::new(
            date!(2025 - 03 - 01),
            &make_market(111.0, 60.5, 1.20)?,
        )?
        .with_confirmed_zero_cashflows_for(["EUR-LEG", "USD-LEG"]);

        let rows = history(
            &initial,
            &[obs1, obs2, obs3],
            &[],
            PricingOptions::default(),
        )?;
        assert_eq!(rows.len(), 3);
        assert!((rows[0].value.amount() - 170.0).abs() < 1e-12);
        assert!((rows[1].pre_trade_value.amount() - 187.20).abs() < 1e-12);
        assert!((rows[1].cashflows.amount() - 9.20).abs() < 1e-12);
        assert!((rows[1].pnl.amount() - 26.40).abs() < 1e-12);
        assert!((rows[1].post_trade_value.amount() - 21.60).abs() < 1e-12);
        assert!((rows[1].financing_transfer.amount() - (-165.60)).abs() < 1e-12);
        assert!((rows[2].value.amount() - 24.25).abs() < 1e-12);
        assert!((rows[2].pnl.amount() - 2.65).abs() < 1e-12);
        assert!((rows[2].return_index - 102.911_996).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn scheduled_rebalance_is_close_effective_and_principal_is_not_pnl() -> Result<()> {
        let legs = vec![
            CompositeLegSpec::new(
                "A",
                crate::instruments::json_loader::InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "A",
                        "A",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("A"),
                ),
                1.0,
            ),
            CompositeLegSpec::new(
                "B",
                crate::instruments::json_loader::InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "B",
                        "B",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("B"),
                ),
                -1.0,
            ),
        ];
        let expressions = IndexMap::from([
            (
                "A".to_string(),
                Expr::bin_op(
                    BinOp::Div,
                    Expr::literal(100.0),
                    Expr::column("leg.A.value"),
                ),
            ),
            (
                "B".to_string(),
                Expr::unary_op(
                    UnaryOp::Neg,
                    Expr::bin_op(
                        BinOp::Div,
                        Expr::literal(100.0),
                        Expr::column("leg.B.value"),
                    ),
                ),
            ),
        ]);
        let spec = CompositeSpec::new(
            "HISTORY",
            Currency::USD,
            Money::from((100_i64, Currency::USD)),
            legs,
            WeightingMethod::UserDefined {
                required_metrics: Vec::new(),
                quantity_expressions: expressions,
                annualization_factor: 252.0,
            },
            RebalanceRule::Dates {
                dates: vec![date!(2025 - 01 - 02)],
            },
        );
        let observations = [
            (date!(2025 - 01 - 01), 100.0, 100.0),
            (date!(2025 - 01 - 02), 200.0, 100.0),
            (date!(2025 - 01 - 03), 220.0, 110.0),
        ]
        .into_iter()
        .map(|(date, a, b)| {
            let market = MarketContext::new()
                .insert_price("A", MarketScalar::unitless(a).expect("valid scalar"))
                .insert_price("B", MarketScalar::unitless(b).expect("valid scalar"));
            Ok(CompositeMarketObservation::new(date, &market)?
                .with_confirmed_zero_cashflows_for(["A", "B"]))
        })
        .collect::<Result<Vec<_>>>()?;

        let rows = history_from_spec(&spec, &[], &observations, &[], PricingOptions::default())?;
        assert_eq!(rows[1].held_state_effective_date, date!(2025 - 01 - 01));
        assert_eq!(
            rows[1].next_state_effective_date,
            Some(date!(2025 - 01 - 02))
        );
        assert_eq!(rows[1].rebalance_trades.len(), 1);
        assert!((rows[1].rebalance_trades[0].quantity_delta + 0.5).abs() < 1.0e-12);
        assert_eq!(rows[2].held_state_effective_date, date!(2025 - 01 - 02));
        assert!(rows[2].pnl.amount().abs() < 1.0e-12);
        Ok(())
    }

    #[test]
    fn custom_pricer_registry_owns_observation_and_post_rebalance_marks() -> Result<()> {
        use crate::pricer::{InstrumentType, ModelKey, Pricer, PricerKey, PricingError, STANDARD};
        use crate::results::ValuationResult;
        use finstack_quant_core::market_data::context::MarketContext;
        use std::sync::Arc;

        struct ShiftedEquity;
        impl Pricer for ShiftedEquity {
            fn key(&self) -> PricerKey {
                PricerKey::new(InstrumentType::Equity, ModelKey::Discounting)
            }
            fn price_dyn(
                &self,
                instrument: &dyn Instrument,
                market: &MarketContext,
                as_of: Date,
            ) -> std::result::Result<ValuationResult, PricingError> {
                let mut result = STANDARD
                    .pricers()
                    .get_pricer(self.key())
                    .expect("registered equity pricer")
                    .price_dyn(instrument, market, as_of)?;
                result.value =
                    Money::from_model_value(result.value.amount() + 5.0, result.value.currency())
                        .map_err(|err| {
                        PricingError::from_core(
                            err,
                            crate::pricer::PricingErrorContext::from_instrument(instrument)
                                .model(ModelKey::Discounting),
                        )
                    })?;
                Ok(result)
            }
        }

        let mut registry = STANDARD.pricers().clone();
        registry.replace(ShiftedEquity);
        let options = PricingOptions::default().with_registry(Arc::new(registry));

        let legs = vec![
            CompositeLegSpec::new(
                "A",
                crate::instruments::json_loader::InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "A",
                        "A",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("A"),
                ),
                1.0,
            ),
            CompositeLegSpec::new(
                "B",
                crate::instruments::json_loader::InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "B",
                        "B",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id("B"),
                ),
                -1.0,
            ),
        ];
        let expressions = IndexMap::from([
            (
                "A".to_string(),
                Expr::bin_op(
                    BinOp::Div,
                    Expr::literal(200.0),
                    Expr::column("leg.A.value"),
                ),
            ),
            (
                "B".to_string(),
                Expr::unary_op(
                    UnaryOp::Neg,
                    Expr::bin_op(BinOp::Div, Expr::literal(50.0), Expr::column("leg.B.value")),
                ),
            ),
        ]);
        let spec = CompositeSpec::new(
            "HISTORY-CUSTOM-REGISTRY",
            Currency::USD,
            Money::from((100_i64, Currency::USD)),
            legs,
            WeightingMethod::UserDefined {
                required_metrics: Vec::new(),
                quantity_expressions: expressions,
                annualization_factor: 252.0,
            },
            RebalanceRule::Dates {
                dates: vec![date!(2025 - 01 - 02)],
            },
        );
        // Shifted equity values are (100, 100) on Jan 1 and (200, 100) on Jan 2-3.
        let observations = [
            (date!(2025 - 01 - 01), 95.0, 95.0),
            (date!(2025 - 01 - 02), 195.0, 95.0),
            (date!(2025 - 01 - 03), 195.0, 95.0),
        ]
        .into_iter()
        .map(|(date, a, b)| {
            let market = MarketContext::new()
                .insert_price("A", MarketScalar::unitless(a).expect("valid scalar"))
                .insert_price("B", MarketScalar::unitless(b).expect("valid scalar"));
            Ok(CompositeMarketObservation::new(date, &market)?
                .with_confirmed_zero_cashflows_for(["A", "B"]))
        })
        .collect::<Result<Vec<_>>>()?;

        for menu in [&[][..], &[MetricId::Delta][..]] {
            let rows = history_from_spec(&spec, &[], &observations, menu, options.clone())?;
            assert_eq!(rows.len(), 3);
            assert!((rows[0].value.amount() - 150.0).abs() < 1.0e-12);
            assert!((rows[1].value.amount() - 350.0).abs() < 1.0e-12);
            assert!((rows[1].pnl.amount() - 200.0).abs() < 1.0e-12);
            assert_eq!(rows[1].rebalance_trades.len(), 1);
            assert!((rows[1].rebalance_trades[0].quantity_delta + 1.0).abs() < 1.0e-12);
            assert!((rows[2].value.amount() - 150.0).abs() < 1.0e-12);
            assert!(
                rows[2].pnl.amount().abs() < 1.0e-12,
                "unchanged market after rebalance must have zero P&L, got {}",
                rows[2].pnl.amount()
            );
            assert!(rows[2].period_return.abs() < 1.0e-12);
        }
        Ok(())
    }
}
