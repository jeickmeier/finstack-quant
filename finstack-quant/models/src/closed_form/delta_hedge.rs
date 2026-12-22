//! Dated ledger of a financed, delta-hedged vanilla option position.

use super::vanilla::{
    BsGreeks, DEFAULT_THETA_DAYS_PER_YEAR, bs_greeks, bs_price, checked_closed_form_value,
};
use crate::types::OptionMarketParams;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::validation::{validate_f64_finite, validate_f64_positive};
use finstack_quant_core::{Error, Result};

/// Remaining lives below this many years (0.03 seconds) are expiry itself:
/// subtracting whole days from a rounded opening life leaves noise of this kind.
const EXPIRY_TOLERANCE_YEARS: f64 = 1e-9;

/// One date of a [`DeltaHedgeLedger`].
///
/// `option_value` and `delta` are per option unit held long. `shares`, `cash`
/// and every income and P&L column are for the whole hedged position, in the
/// currency of the spot.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeltaHedgeRow {
    /// Date of the closing level.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Closing level of the underlying.
    pub spot: f64,
    /// Black–Scholes value of one option unit at the close.
    pub option_value: f64,
    /// Spot delta of one option unit at the close; zero on the expiry date.
    pub delta: f64,
    /// Units of the underlying held after rebalancing, `-quantity × delta`.
    pub shares: f64,
    /// Cash balance after rebalancing; negative when borrowed.
    pub cash: f64,
    /// Interest on the previous cash balance since the previous date.
    pub interest: f64,
    /// Dividend yield on the shares held since the previous date.
    pub dividends: f64,
    /// P&L of option, shares and cash since the previous date.
    pub pnl: f64,
    /// Estimate of `pnl` from the previous date's theta and gamma, plus
    /// interest and dividends.
    pub gamma_theta_pnl: f64,
    /// Sum of `pnl` from the opening date.
    pub cumulative_pnl: f64,
}

/// Daily accounting of an option position hedged with its underlying.
///
/// Produced by [`delta_hedge`]. On every row
/// `cash + shares × spot + quantity × option_value` equals `cumulative_pnl`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeltaHedgeLedger {
    /// Option units held: positive long, negative short.
    pub quantity: f64,
    /// The opening trade, then one row per closing level, in date order.
    pub rows: Vec<DeltaHedgeRow>,
}

impl DeltaHedgeLedger {
    /// Export the ledger with one row per date and the columns of
    /// [`DeltaHedgeRow`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let float = |name: &str, read: fn(&DeltaHedgeRow) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::Float64(self.rows.iter().map(read).collect()),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "date",
                    TableColumnData::Date(self.rows.iter().map(|row| row.date).collect()),
                ),
                float("spot", |row| row.spot),
                float("option_value", |row| row.option_value),
                float("delta", |row| row.delta),
                float("shares", |row| row.shares),
                float("cash", |row| row.cash),
                float("interest", |row| row.interest),
                float("dividends", |row| row.dividends),
                float("pnl", |row| row.pnl),
                float("gamma_theta_pnl", |row| row.gamma_theta_pnl),
                float("cumulative_pnl", |row| row.cumulative_pnl),
            ],
            Default::default(),
        )
    }
}

/// Run a delta hedge of an option through dated closing levels.
///
/// The position trades at its Black–Scholes value on `as_of`, holds
/// `-quantity × delta` units of the underlying and finances both in one cash
/// account. At each close the cash has earned interest at the option's rate,
/// the shares their dividend yield, the option is revalued with the elapsed
/// days off its life, and the shares are rebalanced to the new delta at that
/// close. Volatility, rate and dividend yield stay at their opening values and
/// trading is free.
///
/// Between two dates `Δt` apart (ACT/365F), with the holdings of the first:
///
/// ```text
/// interest  = cash × rate × Δt                  (simple accrual)
/// dividends = shares × new spot × dividend yield × Δt
/// pnl       = interest + dividends + shares × ΔS + quantity × ΔV
/// estimate  = interest + dividends + quantity × (theta × days + ½ gamma ΔS²)
/// ```
///
/// A close on the expiry date values the option at its payoff and closes the
/// hedge, so that row's delta and shares are zero.
///
/// # Arguments
///
/// * `market` - Opening inputs of one option unit on `as_of`: positive spot and
///   strike in the same units, continuously compounded decimal rate and
///   dividend yield, positive annual decimal volatility, and a positive life in
///   years counted ACT/365F.
/// * `quantity` - Option units held, nonzero: positive for a long position,
///   negative for a short one.
/// * `as_of` - Opening trade date, on which the underlying is at `market.spot`.
/// * `closes` - `(date, level)` pairs after `as_of` in strictly increasing date
///   order, none past the option's expiry. Levels are positive and in the units
///   of `market.spot`.
///
/// # Errors
///
/// Returns a validation error for an invalid market, a zero or nonfinite
/// quantity, no closes, dates out of order, a date past expiry, a nonpositive
/// level, or a result that is not finite.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::closed_form::delta_hedge;
/// use finstack_quant_models::types::{OptionMarketParams, OptionType};
/// use time::macros::date;
///
/// let call = OptionMarketParams {
///     spot: 100.0,
///     strike: 100.0,
///     rate: 0.05,
///     dividend_yield: 0.02,
///     volatility: 0.2,
///     time_to_expiry: 1.0,
///     option_type: OptionType::Call,
/// };
/// let ledger = delta_hedge(
///     &call,
///     -1.0,
///     date!(2025 - 01 - 15),
///     &[(date!(2025 - 01 - 16), 100.5), (date!(2025 - 01 - 17), 99.8)],
/// )?;
/// assert_eq!(ledger.rows.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Discrete delta hedging and its gamma-theta P&L: `docs/REFERENCES.md#hull-options-futures`
pub fn delta_hedge(
    market: &OptionMarketParams,
    quantity: f64,
    as_of: Date,
    closes: &[(Date, f64)],
) -> Result<DeltaHedgeLedger> {
    market.validate()?;
    validate_f64_positive(market.time_to_expiry, "OptionMarketParams.time_to_expiry")?;
    validate_f64_finite(quantity, "quantity")?;
    if quantity == 0.0 {
        return Err(Error::Validation(
            "delta hedge quantity must be nonzero".into(),
        ));
    }
    if closes.is_empty() {
        return Err(Error::Validation(
            "delta hedge requires at least one closing level after as_of".into(),
        ));
    }

    let (value, mut greeks) = mark(market)?;
    let delta = greeks.map_or(0.0, |g| g.get_delta());
    let shares = 0.0 - quantity * delta;
    let mut previous = DeltaHedgeRow {
        date: as_of,
        spot: market.spot,
        option_value: value,
        delta,
        shares,
        cash: -quantity * value - shares * market.spot,
        interest: 0.0,
        dividends: 0.0,
        pnl: 0.0,
        gamma_theta_pnl: 0.0,
        cumulative_pnl: 0.0,
    };
    let mut rows = Vec::with_capacity(closes.len() + 1);
    let years = |from: Date, to: Date| {
        DayCount::Act365F.year_fraction(from, to, DayCountContext::default())
    };
    for &(date, spot) in closes {
        if date <= previous.date {
            return Err(Error::Validation(format!(
                "delta hedge dates must increase strictly from as_of; {date} follows {}",
                previous.date
            )));
        }
        let remaining = market.time_to_expiry - years(as_of, date)?;
        if remaining < -EXPIRY_TOLERANCE_YEARS {
            return Err(Error::Validation(format!(
                "delta hedge date {date} is past the option's expiry, {} years after {as_of}",
                market.time_to_expiry
            )));
        }
        let (option_value, next_greeks) = mark(&OptionMarketParams {
            spot,
            time_to_expiry: if remaining < EXPIRY_TOLERANCE_YEARS {
                0.0
            } else {
                remaining
            },
            ..market.clone()
        })?;
        let elapsed = years(previous.date, date)?;
        let interest = previous.cash * market.rate * elapsed;
        let dividends = previous.shares * spot * market.dividend_yield * elapsed;
        let carry = interest + dividends;
        let spot_move = spot - previous.spot;
        let pnl =
            carry + previous.shares * spot_move + quantity * (option_value - previous.option_value);
        let gamma_theta_pnl = carry
            + quantity
                * greeks.map_or(0.0, |g| {
                    g.get_theta() * elapsed * DEFAULT_THETA_DAYS_PER_YEAR
                        + 0.5 * g.get_gamma() * spot_move * spot_move
                });
        let delta = next_greeks.map_or(0.0, |g| g.get_delta());
        let shares = 0.0 - quantity * delta;
        let row = DeltaHedgeRow {
            date,
            spot,
            option_value,
            delta,
            shares,
            cash: checked_closed_form_value(
                previous.cash + carry - (shares - previous.shares) * spot,
                "delta hedge cash",
            )?,
            interest,
            dividends,
            pnl,
            gamma_theta_pnl: checked_closed_form_value(gamma_theta_pnl, "delta hedge estimate")?,
            cumulative_pnl: checked_closed_form_value(
                previous.cumulative_pnl + pnl,
                "delta hedge P&L",
            )?,
        };
        rows.push(std::mem::replace(&mut previous, row));
        greeks = next_greeks;
    }
    rows.push(previous);
    Ok(DeltaHedgeLedger { quantity, rows })
}

/// Unit value and Greeks. An option at expiry is worth its payoff and has no
/// Greeks; a live one always has them, because its volatility is positive.
fn mark(market: &OptionMarketParams) -> Result<(f64, Option<BsGreeks>)> {
    Ok((
        bs_price(market)?,
        bs_greeks(market, DEFAULT_THETA_DAYS_PER_YEAR)?,
    ))
}

#[cfg(test)]
#[path = "tests/delta_hedge.rs"]
mod tests;
