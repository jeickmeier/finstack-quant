//! Liquidity measures read from one instrument's daily close and volume history.

use super::{amihud_illiquidity, invalid_input, kyle_volume_proxy, roll_effective_spread};
use finstack_quant_core::Result;
use finstack_quant_core::math::stats::simple_returns;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use serde::{Deserialize, Serialize};

/// Liquidity measures of one instrument from its daily closes and traded volumes.
///
/// Built by [`trading_liquidity`]. Returns are the simple close-to-close
/// returns; each return is paired with the volume of the day it ends on, so the
/// first day's volume enters only the average daily volume.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TradingLiquidity {
    /// Number of daily observations (closes) in the history.
    pub observation_days: u32,
    /// Last close in currency per traded unit.
    pub last_close: f64,
    /// Mean traded units per day over every day of the history.
    pub avg_daily_volume: f64,
    /// Roll's relative full spread (see [`roll_effective_spread`]); null when the
    /// adjacent-return covariance is not negative.
    pub roll_spread: Option<f64>,
    /// Amihud illiquidity, mean absolute return per unit of cash traded
    /// (close times volume), in inverse currency (see [`amihud_illiquidity`]).
    pub amihud: Option<f64>,
    /// Kyle volume proxy at the last close, in currency per traded unit
    /// squared (see [`kyle_volume_proxy`]).
    pub kyle_proxy: Option<f64>,
}

/// Read the spread, illiquidity and volume measures from a daily history.
///
/// # Arguments
///
/// * `closes` - Finite positive daily closing prices in chronological order,
///   currency per traded unit; at least two.
/// * `volumes` - Strictly positive traded units (shares or contracts) for the
///   same days, aligned with `closes`.
///
/// # Errors
///
/// Returns a validation error when the series differ in length, hold fewer
/// than two days or more than `u32::MAX`, or contain a nonpositive or
/// nonfinite price or volume; estimator errors propagate.
pub fn trading_liquidity(closes: &[f64], volumes: &[f64]) -> Result<TradingLiquidity> {
    if closes.len() != volumes.len() {
        return Err(invalid_input("closes and volumes must have equal lengths"));
    }
    let Some(&last_close) = closes.last().filter(|_| closes.len() >= 2) else {
        return Err(invalid_input("a trading history needs at least two days"));
    };
    if volumes.iter().any(|&v| !v.is_finite() || v <= 0.0) {
        return Err(invalid_input("volumes must be finite and positive"));
    }
    let observation_days = u32::try_from(closes.len())
        .map_err(|_| invalid_input("a trading history holds at most u32::MAX days"))?;
    let returns = simple_returns(closes)?;
    let traded = &volumes[1..];
    let cash_traded: Vec<f64> = closes[1..]
        .iter()
        .zip(traded)
        .map(|(close, volume)| close * volume)
        .collect();
    Ok(TradingLiquidity {
        observation_days,
        last_close,
        avg_daily_volume: neumaier_sum(volumes.iter().copied())? / closes.len() as f64,
        roll_spread: roll_effective_spread(&returns)?,
        amihud: amihud_illiquidity(&returns, &cash_traded)?,
        kyle_proxy: kyle_volume_proxy(&returns, traded, last_close)?,
    })
}

impl TradingLiquidity {
    /// Traded units a position value buys at the last close.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite position value in the close's currency; its sign is
    ///   kept, so a short position gives negative units.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a nonfinite value.
    pub fn units_for_value(&self, value: f64) -> Result<f64> {
        if !value.is_finite() {
            return Err(invalid_input("position value must be finite"));
        }
        Ok(value / self.last_close)
    }

    /// Export the measures as one table row with the field names as columns.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let nullable =
            |name, value| TableColumn::new(name, TableColumnData::NullableFloat64(vec![value]));
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "observation_days",
                    TableColumnData::Int64(vec![i64::from(self.observation_days)]),
                ),
                TableColumn::new(
                    "last_close",
                    TableColumnData::Float64(vec![self.last_close]),
                ),
                TableColumn::new(
                    "avg_daily_volume",
                    TableColumnData::Float64(vec![self.avg_daily_volume]),
                ),
                nullable("roll_spread", self.roll_spread),
                nullable("amihud", self.amihud),
                nullable("kyle_proxy", self.kyle_proxy),
            ],
            Default::default(),
        )
    }
}
