//! A cash-funded, single-ticket decision with all other credit balances held fixed.
//!
//! The feasible set for one ticket is an interval. Every linear limit is
//! monotone in its funded balance. The best buy and trim are therefore at
//! their respective endpoints or at the current balance. Checking the minimum
//! ticket at each endpoint is exact for this problem, including the option to
//! pass. Multi-position rebalancing lives in the portfolio optimizer.

use crate::{Error, Result};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// Relative tolerance for comparing computed slacks and rate differences.
pub(super) const ROUNDING: f64 = 32.0 * f64::EPSILON;

/// Dated, long-only credit book and frozen candidates in one currency.
/// Cash equals capital less current funded balances. Cash consumes no risk limits.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditAllocationSpec {
    /// Decision date. Every input row must come from this date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Currency of all balances, limits expressed as amounts and decision P&L.
    pub base_currency: Currency,
    /// Common positive holding period in months for all returns and loss rates.
    pub horizon_months: u32,
    /// Positive funded capital including available cash, in base currency.
    pub capital: f64,
    /// Simple return on cash over the holding period, as a decimal fraction.
    pub cash_return: f64,
    /// Hard limits for both the opening book and the proposed book.
    pub limits: CreditMandate,
    /// Unique facilities, including eligible candidates at zero funded balance.
    pub positions: Vec<CreditOpportunity>,
}

/// Hard limits applied uniformly to each named group and to the whole book.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditMandate {
    /// Minimum uninvested cash in base currency.
    pub cash_floor: f64,
    /// Maximum aggregate funded fraction of capital for any one ultimate parent.
    pub parent_cap: f64,
    /// Maximum aggregate funded fraction of capital for any one sector.
    pub sector_cap: f64,
    /// Maximum aggregate funded fraction of capital for any one rating grade.
    pub rating_cap: f64,
    /// Maximum one-way funded change divided by capital, excluding the cash leg.
    pub turnover_cap: f64,
    /// Maximum total expected loss in base currency over the horizon.
    pub loss_limit: f64,
    /// Maximum total loss in the supplied downside scenario, in base currency.
    pub stress_limit: f64,
    /// Maximum sum of commitments including undrawn balances, in base currency.
    pub committed_limit: f64,
    /// Maximum capital-weighted duration in years, with zero duration on cash.
    pub duration_limit: f64,
}

/// Frozen per-facility economics. Rates are decimal fractions of funded
/// principal over the common horizon. Exposure and loss scale linearly with size.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditOpportunity {
    /// Unique facility identifier, also used to break ties deterministically.
    pub id: String,
    /// Ultimate parent obligor identifier, independent of the owning account.
    pub parent: String,
    /// Sector label used for the funded concentration limit.
    pub sector: String,
    /// Grade label used for the funded concentration limit.
    pub rating: String,
    /// Valuation and forecast input date, which must match the book date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Current funded balance in base currency. Zero designates a candidate.
    pub funded: f64,
    /// Smallest permitted closing funded balance. Set equal to funded to prevent sales.
    pub min_funded: f64,
    /// Largest permitted closing funded balance, allowing for availability and settlement.
    pub max_funded: f64,
    /// Minimum absolute amount for a nonzero buy or trim in base currency.
    pub minimum_ticket: f64,
    /// Committed amount per unit funded, at least one. Applies before and after a trade.
    pub commitment_ratio: f64,
    /// Nonnegative effective duration in years.
    pub duration: f64,
    /// Holding-period carry, fees and roll net of funding and hedging, before
    /// expected credit loss and trade costs. Exclude embedded default losses.
    pub return_before_loss: f64,
    /// Expected credit loss per unit funded, deducted once from return.
    pub expected_loss: f64,
    /// Standalone downside loss per unit funded, separate from expected loss.
    pub stress_loss: f64,
    /// One-way implementation cost per absolute unit traded, charged to horizon P&L.
    pub trade_cost: f64,
}

/// Direction of a single cash-funded decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditAction {
    /// Increase a facility with cash.
    Buy,
    /// Retain the current balance.
    Hold,
    /// Reduce a facility and retain the proceeds in cash.
    Trim,
    /// Decline a new opportunity.
    Pass,
}

/// One facility's exposure and additive loss contributions to a book.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditContribution {
    /// Facility identifier from the frozen opportunity set.
    pub id: String,
    /// Funded principal in base currency.
    pub funded: f64,
    /// Fraction of funded capital invested in the facility.
    pub weight: f64,
    /// Total commitment including the undrawn component in base currency.
    pub committed: f64,
    /// Expected loss contribution in base currency.
    pub expected_loss: f64,
    /// Downside loss contribution in base currency.
    pub stress_loss: f64,
    /// Remaining aggregate funded capacity at the ultimate parent in base currency.
    pub parent_room: f64,
    /// Remaining aggregate funded capacity in this sector in base currency.
    pub sector_room: f64,
    /// Remaining aggregate funded capacity in this grade in base currency.
    pub rating_room: f64,
}

/// Reconciled book totals with fixed horizon economics and the cash leg.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditBook {
    /// Uninvested base-currency capital before horizon P&L, negative when a
    /// compared policy funds more than the capital.
    pub cash: f64,
    /// Capital invested in credit, in base currency.
    pub funded: f64,
    /// Total committed credit including undrawn balances in base currency.
    pub committed: f64,
    /// Weighted duration of total capital, in years.
    pub duration: f64,
    /// One-way traded principal divided by capital, excluding the cash leg.
    pub turnover: f64,
    /// Expected credit loss in base currency.
    pub expected_loss: f64,
    /// Downside scenario loss in base currency.
    pub stress_loss: f64,
    /// Single transaction cost in base currency.
    pub trade_cost: f64,
    /// Expected net profit in base currency including cash earnings.
    pub net_return: f64,
    /// Expected net credit profit excluding cash, divided by funded principal when positive.
    pub funded_return: Option<f64>,
    /// Expected net credit profit excluding cash, divided by committed capital when positive.
    pub committed_return: Option<f64>,
    /// Per-facility contributions and remaining group limits in input order.
    pub positions: Vec<CreditContribution>,
}

/// One limit that a book breaks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditBreach {
    /// Mandate or facility field, for example `parent_cap` or `minimum_ticket`.
    pub limit: String,
    /// Facility, parent, sector or grade concerned, absent for a whole-book limit.
    pub key: Option<String>,
    /// Amount in the book, in the units of the limit. Group caps use base currency.
    pub actual: f64,
    /// Limit that applies, a floor for `cash_floor`, `min_funded` and `minimum_ticket`.
    pub allowed: f64,
}

impl CreditBreach {
    pub(super) fn new(limit: &str, key: Option<&str>, actual: f64, allowed: f64) -> Self {
        Self {
            limit: limit.to_owned(),
            key: key.map(str::to_owned),
            actual,
            allowed,
        }
    }
}

/// Standalone alternative to the best ticket, measured against no trade.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditTicket {
    /// Facility being evaluated.
    pub position_id: String,
    /// Recommended trade direction for this facility in isolation.
    pub action: CreditAction,
    /// Absolute change in funded principal in base currency, zero for no trade.
    pub amount: f64,
    /// Continuous capacity in the evaluated direction before the minimum ticket.
    pub capacity: f64,
    /// Additional expected net profit versus no trade, in base currency.
    pub incremental_return: f64,
    /// Limiting mandate or facility fields, including a blocking minimum ticket.
    pub binding_limits: Vec<String>,
}

/// Best single-ticket change compared with the original cash-funded book.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditAllocation {
    /// Common decision and input date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Currency used for every amount.
    pub base_currency: Currency,
    /// Common return horizon in months.
    pub horizon_months: u32,
    /// Funded capital including cash in base currency.
    pub capital: f64,
    /// Highest-ranked facility, including the evaluated name for a pass or hold.
    pub position_id: String,
    /// Selected action. No trade wins ties with zero incremental profit.
    pub action: CreditAction,
    /// Absolute funded principal traded in base currency.
    pub amount: f64,
    /// Continuous size in the evaluated direction before the minimum ticket.
    pub capacity: f64,
    /// Expected net profit improvement in base currency relative to no trade.
    pub incremental_return: f64,
    /// Limits determining capacity or blocking the trade.
    pub binding_limits: Vec<String>,
    /// Opening balances and the no-trade profit benchmark.
    pub before: CreditBook,
    /// Independently reconstructed balances and risk under the selected action.
    pub after: CreditBook,
    /// Other standalone opportunities in descending incremental profit order.
    pub alternatives: Vec<CreditTicket>,
}

impl CreditAllocation {
    /// Export the selected ticket and the alternatives, one row each.
    ///
    /// The selected ticket comes first (`selected` true), then the
    /// alternatives in descending incremental-profit order. Columns:
    /// `position_id`, `selected`, `action` (`buy`, `hold`, `trim`, `pass`),
    /// `capacity`, `amount` and `incremental_return` in base currency, and
    /// `binding_limits`, the limiting field names joined by `", "` (empty when
    /// nothing binds).
    ///
    /// # Errors
    ///
    /// Returns an error if an action label cannot be encoded or the columns
    /// fail table validation.
    pub fn to_ticket_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let selected = CreditTicket {
            position_id: self.position_id.clone(),
            action: self.action,
            amount: self.amount,
            capacity: self.capacity,
            incremental_return: self.incremental_return,
            binding_limits: self.binding_limits.clone(),
        };
        let rows: Vec<&CreditTicket> = std::iter::once(&selected)
            .chain(self.alternatives.iter())
            .collect();
        let float = |name, value: fn(&CreditTicket) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::Float64(rows.iter().map(|row| value(row)).collect()),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(
                        rows.iter().map(|row| row.position_id.clone()).collect(),
                    ),
                ),
                TableColumn::new(
                    "selected",
                    TableColumnData::Boolean((0..rows.len()).map(|i| i == 0).collect()),
                ),
                TableColumn::new(
                    "action",
                    TableColumnData::String(
                        rows.iter()
                            .map(|row| serde_label(&row.action))
                            .collect::<finstack_quant_core::Result<Vec<_>>>()?,
                    ),
                ),
                float("capacity", |row| row.capacity),
                float("amount", |row| row.amount),
                float("incremental_return", |row| row.incremental_return),
                TableColumn::new(
                    "binding_limits",
                    TableColumnData::String(
                        rows.iter()
                            .map(|row| row.binding_limits.join(", "))
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }

    /// Export the book totals before and after the selected ticket.
    ///
    /// One row per total, in the order `cash`, `funded`, `committed`,
    /// `duration` (years), `turnover` (fraction of capital), `expected_loss`,
    /// `stress_loss`, `trade_cost`, `net_return` (base currency),
    /// `funded_return` and `committed_return` (decimal fractions, null when
    /// undefined). Columns: `metric`, `before`, `after`.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_book_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        type BookTotal = (&'static str, fn(&CreditBook) -> Option<f64>);
        let rows: [BookTotal; 11] = [
            ("cash", |b| Some(b.cash)),
            ("funded", |b| Some(b.funded)),
            ("committed", |b| Some(b.committed)),
            ("duration", |b| Some(b.duration)),
            ("turnover", |b| Some(b.turnover)),
            ("expected_loss", |b| Some(b.expected_loss)),
            ("stress_loss", |b| Some(b.stress_loss)),
            ("trade_cost", |b| Some(b.trade_cost)),
            ("net_return", |b| Some(b.net_return)),
            ("funded_return", |b| b.funded_return),
            ("committed_return", |b| b.committed_return),
        ];
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "metric",
                    TableColumnData::String(
                        rows.iter().map(|(name, _)| (*name).to_owned()).collect(),
                    ),
                ),
                TableColumn::new(
                    "before",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|(_, value)| value(&self.before)).collect(),
                    ),
                ),
                TableColumn::new(
                    "after",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|(_, value)| value(&self.after)).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }

    /// Export each facility's contribution and remaining limit room, before
    /// and after the selected ticket.
    ///
    /// Rows run through the `before` book in input order, then the `after`
    /// book. Columns: `book` (`before` or `after`), `id`, `funded`, `weight`
    /// (fraction of funded capital), `committed`, `expected_loss`,
    /// `stress_loss`, and `parent_room`, `sector_room` and `rating_room`, the
    /// funded capacity left under each group cap, all in base currency except
    /// `weight`.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_position_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let rows: Vec<(&str, &CreditContribution)> =
            [("before", &self.before), ("after", &self.after)]
                .into_iter()
                .flat_map(|(book, totals)| totals.positions.iter().map(move |row| (book, row)))
                .collect();
        let float = |name, value: fn(&CreditContribution) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::Float64(rows.iter().map(|(_, row)| value(row)).collect()),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "book",
                    TableColumnData::String(
                        rows.iter().map(|(book, _)| (*book).to_owned()).collect(),
                    ),
                ),
                TableColumn::new(
                    "id",
                    TableColumnData::String(rows.iter().map(|(_, row)| row.id.clone()).collect()),
                ),
                float("funded", |row| row.funded),
                float("weight", |row| row.weight),
                float("committed", |row| row.committed),
                float("expected_loss", |row| row.expected_loss),
                float("stress_loss", |row| row.stress_loss),
                float("parent_room", |row| row.parent_room),
                float("sector_room", |row| row.sector_room),
                float("rating_room", |row| row.rating_room),
            ],
            Default::default(),
        )
    }
}

fn nonnegative(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

fn fraction(x: f64) -> bool {
    (0.0..=1.0).contains(&x)
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.trim() == key
}

fn validate(spec: &CreditAllocationSpec) -> Result<()> {
    let m = &spec.limits;
    if spec.positions.is_empty()
        || spec.horizon_months == 0
        || !nonnegative(spec.capital)
        || spec.capital <= 0.0
        || !spec.cash_return.is_finite()
    {
        return Err(Error::invalid_input(
            "credit allocation requires positions, positive capital and horizon, and finite cash return",
        ));
    }
    if ![m.parent_cap, m.sector_cap, m.rating_cap, m.turnover_cap]
        .into_iter()
        .all(fraction)
        || ![
            m.cash_floor,
            m.loss_limit,
            m.stress_limit,
            m.committed_limit,
            m.duration_limit,
        ]
        .into_iter()
        .all(nonnegative)
    {
        return Err(Error::invalid_input(
            "credit mandate requires share caps in [0, 1] and finite nonnegative amounts and duration",
        ));
    }
    let mut ids = BTreeSet::new();
    for p in &spec.positions {
        if ![&p.id, &p.parent, &p.sector, &p.rating]
            .into_iter()
            .all(|key| valid_key(key))
            || !ids.insert(&p.id)
        {
            return Err(Error::invalid_input(
                "each facility needs a unique id and nonempty, trimmed parent, sector and rating tags",
            ));
        }
        if p.as_of != spec.as_of {
            return Err(Error::invalid_input(format!(
                "facility '{}' as_of must equal the decision date",
                p.id
            )));
        }
        if ![
            p.funded,
            p.min_funded,
            p.max_funded,
            p.minimum_ticket,
            p.duration,
            p.expected_loss,
            p.stress_loss,
            p.commitment_ratio,
        ]
        .into_iter()
        .all(nonnegative)
            || p.min_funded > p.funded
            || p.funded > p.max_funded
            || p.commitment_ratio < 1.0
            || !fraction(p.trade_cost)
            || !p.return_before_loss.is_finite()
        {
            return Err(Error::invalid_input(format!(
                "invalid credit balances, loss rates, duration or return inputs for '{}'",
                p.id
            )));
        }
    }
    Ok(())
}

type Exposure<'a> = BTreeMap<&'a str, NeumaierAccumulator>;

/// Mandate and facility limits that a proposed book breaks.
#[derive(Default)]
struct Limits(Vec<CreditBreach>);

impl Limits {
    // Signed room, with differences at rounding level treated as none. A
    // product such as 100 × 0.07 can round a binding cap upward.
    fn room(limit: f64, used: f64) -> Result<f64> {
        let slack = limit - used;
        if !slack.is_finite() {
            return Err(Error::invalid_input("credit limit is not representable"));
        }
        let tolerance = ROUNDING * limit.abs().max(used.abs());
        Ok(if slack.abs() <= tolerance { 0.0 } else { slack })
    }

    fn check(&mut self, room: f64, breach: CreditBreach) {
        if room < 0.0 && !self.0.contains(&breach) {
            self.0.push(breach);
        }
    }

    fn at_most(&mut self, name: &str, key: Option<&str>, actual: f64, limit: f64) -> Result<f64> {
        let room = Self::room(limit, actual)?;
        self.check(room, CreditBreach::new(name, key, actual, limit));
        Ok(room)
    }

    fn at_least(&mut self, name: &str, key: Option<&str>, actual: f64, limit: f64) -> Result<f64> {
        let room = Self::room(actual, limit)?;
        self.check(room, CreditBreach::new(name, key, actual, limit));
        Ok(room)
    }
}

/// Closing balance of one facility and the principal traded to reach it.
pub(super) struct Closing {
    pub(super) funded: f64,
    pub(super) traded: f64,
}

/// Closing balances under at most one ticket, in position order.
fn closing(spec: &CreditAllocationSpec, trade: Option<&CreditTicket>) -> Vec<Closing> {
    let one = |p: &CreditOpportunity| {
        let Some(t) = trade.filter(|t| t.position_id == p.id) else {
            return Closing {
                funded: p.funded,
                traded: 0.0,
            };
        };
        // When selling the full permitted balance, reconstruct directly
        // from the floor to avoid subtracting two nearly equal balances.
        let funded = if t.amount == 0.0 {
            p.funded
        } else if t.action == CreditAction::Buy {
            p.funded + t.amount
        } else if t.amount >= p.funded - p.min_funded {
            p.min_funded
        } else {
            p.funded - t.amount
        };
        Closing {
            funded,
            traded: t.amount,
        }
    };
    spec.positions.iter().map(one).collect()
}

/// Recompute a book from its closing balances and list every limit it breaks.
/// In particular, checking a selected book does not consume the headroom used
/// during ticket selection.
pub(super) fn measure(
    spec: &CreditAllocationSpec,
    closing: &[Closing],
) -> Result<(CreditBook, Vec<CreditBreach>)> {
    let mut limits = Limits::default();
    let mut parents = Exposure::new();
    let mut sectors = Exposure::new();
    let mut ratings = Exposure::new();
    let mut profit = NeumaierAccumulator::new();
    let mut duration = NeumaierAccumulator::new();
    let mut positions = Vec::with_capacity(spec.positions.len());
    for (p, &Closing { funded, traded }) in spec.positions.iter().zip(closing) {
        let id = Some(p.id.as_str());
        if traded > 0.0 {
            limits.at_least("minimum_ticket", id, traded, p.minimum_ticket)?;
        }
        limits.at_most("max_funded", id, funded, p.max_funded)?;
        limits.at_least("min_funded", id, funded, p.min_funded)?;
        parents.entry(&p.parent).or_default().add(funded)?;
        sectors.entry(&p.sector).or_default().add(funded)?;
        ratings.entry(&p.rating).or_default().add(funded)?;
        let weight = funded / spec.capital;
        duration.add(weight * p.duration)?;
        profit.add(funded * (p.return_before_loss - p.expected_loss))?;
        positions.push(CreditContribution {
            id: p.id.clone(),
            funded,
            weight,
            committed: funded * p.commitment_ratio,
            expected_loss: funded * p.expected_loss,
            stress_loss: funded * p.stress_loss,
            parent_room: 0.0,
            sector_room: 0.0,
            rating_room: 0.0,
        });
    }
    let m = &spec.limits;
    let capital = spec.capital;
    let mut group_room = |name, exposure: &Exposure<'_>, key: &str, cap: f64| {
        let amount = exposure
            .get(key)
            .ok_or_else(|| Error::invalid_input("missing concentration bucket"))?;
        limits.at_most(name, Some(key), amount.get_total()?, capital * cap)
    };
    for (p, row) in spec.positions.iter().zip(&mut positions) {
        row.parent_room = group_room("parent_cap", &parents, &p.parent, m.parent_cap)?;
        row.sector_room = group_room("sector_cap", &sectors, &p.sector, m.sector_cap)?;
        row.rating_room = group_room("rating_cap", &ratings, &p.rating, m.rating_cap)?;
    }
    let funded = neumaier_sum(positions.iter().map(|p| p.funded))?;
    // Rounding excuses overspending but must not erase a small positive balance.
    let cash = Limits::room(capital, funded)?.max(capital - funded);
    let traded = neumaier_sum(closing.iter().map(|c| c.traded))?;
    let turnover = traded / capital;
    let trade_cost = neumaier_sum(
        spec.positions
            .iter()
            .zip(closing)
            .map(|(p, c)| c.traded * p.trade_cost),
    )?;
    let committed = neumaier_sum(positions.iter().map(|p| p.committed))?;
    let expected_loss = neumaier_sum(positions.iter().map(|p| p.expected_loss))?;
    let stress_loss = neumaier_sum(positions.iter().map(|p| p.stress_loss))?;
    let duration = duration.get_total()?;
    limits.at_least("cash_floor", None, cash, m.cash_floor)?;
    limits.at_most("turnover_cap", None, turnover, m.turnover_cap)?;
    limits.at_most("committed_limit", None, committed, m.committed_limit)?;
    limits.at_most("duration_limit", None, duration, m.duration_limit)?;
    limits.at_most("loss_limit", None, expected_loss, m.loss_limit)?;
    limits.at_most("stress_limit", None, stress_loss, m.stress_limit)?;
    profit.add(-trade_cost)?;
    let credit_profit = profit.get_total()?;
    let net_return = neumaier_sum([credit_profit, cash * spec.cash_return])?;
    let funded_return = (funded > 0.0).then(|| credit_profit / funded);
    let committed_return = (committed > 0.0).then(|| credit_profit / committed);
    if funded_return
        .into_iter()
        .chain(committed_return)
        .any(|v| !v.is_finite())
    {
        return Err(Error::invalid_input("credit return overflow"));
    }
    let book = CreditBook {
        cash,
        funded,
        committed,
        duration,
        turnover,
        expected_loss,
        stress_loss,
        trade_cost,
        net_return,
        funded_return,
        committed_return,
        positions,
    };
    Ok((book, limits.0))
}

fn book(spec: &CreditAllocationSpec, trade: Option<&CreditTicket>) -> Result<CreditBook> {
    let (book, breaches) = measure(spec, &closing(spec, trade))?;
    match breaches.first() {
        None => Ok(book),
        Some(b) => Err(Error::invalid_input(format!(
            "credit mandate '{}' is broken{}: {} against a limit of {}",
            b.limit,
            b.key
                .as_ref()
                .map_or(String::new(), |key| format!(" by '{key}'")),
            b.actual,
            b.allowed
        ))),
    }
}

/// Largest balance that `rate` per unit leaves inside a limit.
pub(super) fn capacity(limit: f64, used: f64, rate: f64) -> f64 {
    if rate <= 0.0 {
        return f64::INFINITY;
    }
    let slack = limit - used;
    if slack <= ROUNDING * limit.max(used) {
        return 0.0;
    }
    slack / rate
}

fn ticket(
    spec: &CreditAllocationSpec,
    before: &CreditBook,
    p: &CreditOpportunity,
    row: &CreditContribution,
) -> Result<CreditTicket> {
    let m = &spec.limits;
    let edge = neumaier_sum([p.return_before_loss, -p.expected_loss, -spec.cash_return])?;
    let trim = edge < 0.0 && p.funded > 0.0;
    let gain = if trim { -edge } else { edge } - p.trade_cost;
    let mut bounds = vec![("turnover_cap", m.turnover_cap * spec.capital)];
    if trim {
        bounds.push(("min_funded", p.funded - p.min_funded));
    } else {
        bounds.extend([
            ("max_funded", p.max_funded - p.funded),
            ("cash_floor", capacity(before.cash, m.cash_floor, 1.0)),
            ("parent_cap", row.parent_room),
            ("sector_cap", row.sector_room),
            ("rating_cap", row.rating_room),
            (
                "loss_limit",
                capacity(m.loss_limit, before.expected_loss, p.expected_loss),
            ),
            (
                "stress_limit",
                capacity(m.stress_limit, before.stress_loss, p.stress_loss),
            ),
            (
                "committed_limit",
                capacity(m.committed_limit, before.committed, p.commitment_ratio),
            ),
            (
                "duration_limit",
                capacity(m.duration_limit, before.duration, p.duration) * spec.capital,
            ),
        ]);
    }
    let mut capacity = bounds.iter().map(|(_, v)| *v).fold(f64::INFINITY, f64::min);
    // Division by a decimal loss rate can round an exactly affordable ticket
    // just below its minimum. Preserve the stated amount when indistinguishable
    // at the mandate tolerance. The selected book is checked again at this size.
    if capacity < p.minimum_ticket && p.minimum_ticket - capacity <= ROUNDING * p.minimum_ticket {
        capacity = p.minimum_ticket;
    }
    let mut binding_limits: Vec<String> = bounds
        .iter()
        .filter(|(_, v)| (*v - capacity).abs() <= ROUNDING * capacity)
        .map(|(name, _)| (*name).to_string())
        .collect();
    if capacity < p.minimum_ticket {
        binding_limits.push("minimum_ticket".to_string());
    }
    // A mathematically even trade (for example, 10% less 8% versus 2%
    // cash) must not win solely because decimal rates rounded differently.
    let rate_scale = p
        .return_before_loss
        .abs()
        .max(p.expected_loss)
        .max(spec.cash_return.abs())
        .max(p.trade_cost);
    let eligible = gain > ROUNDING * rate_scale && capacity > 0.0 && capacity >= p.minimum_ticket;
    let (action, amount) = match (eligible, trim, p.funded > 0.0) {
        (true, true, _) => (CreditAction::Trim, capacity),
        (true, false, _) => (CreditAction::Buy, capacity),
        (false, _, true) => (CreditAction::Hold, 0.0),
        (false, _, false) => (CreditAction::Pass, 0.0),
    };
    let incremental_return = if eligible { gain * capacity } else { 0.0 };
    if !incremental_return.is_finite() || (eligible && incremental_return <= 0.0) {
        return Err(Error::invalid_input(
            "incremental credit profit is not representable",
        ));
    }
    Ok(CreditTicket {
        position_id: p.id.clone(),
        action,
        amount,
        capacity,
        incremental_return,
        binding_limits,
    })
}

/// Choose a single long-only credit purchase or trim against the cash benchmark.
///
/// Each candidate competes for the same cash and limits. Recommendations are
/// mutually exclusive. The best positive incremental profit wins, with facility
/// IDs breaking ties. If no trade improves the book, report a pass when a new
/// facility is present, otherwise a hold. The opening book must comply already.
/// Differences within 32 machine epsilons of the rate scale count as a tie.
///
/// All stress and expected losses are additive supplied amounts per unit funded.
/// This screen does not reprice instruments or model correlated tail losses.
/// Reprice the proposed book before execution.
///
/// # Arguments
///
/// * `spec` - Complete as-of opportunity set including the existing book,
///   funded capital, base currency, horizon returns and linear mandate. Blank
///   categories, inconsistent dates, invalid amounts and breaches are errors.
pub fn credit_allocation(spec: &CreditAllocationSpec) -> Result<CreditAllocation> {
    validate(spec)?;
    let before = book(spec, None)?;
    let mut ranked = spec
        .positions
        .iter()
        .zip(&before.positions)
        .map(|(p, row)| ticket(spec, &before, p, row))
        .collect::<Result<Vec<_>>>()?;
    ranked.sort_by(|a, b| {
        b.incremental_return
            .total_cmp(&a.incremental_return)
            .then_with(|| (b.action == CreditAction::Pass).cmp(&(a.action == CreditAction::Pass)))
            .then_with(|| a.position_id.cmp(&b.position_id))
    });
    let mut ranked = ranked.into_iter();
    let best = ranked
        .next()
        .ok_or_else(|| Error::invalid_input("empty credit opportunity set"))?;
    let after = book(spec, Some(&best))?;
    let improvement = after.net_return - before.net_return;
    let scale = before
        .net_return
        .abs()
        .max(after.net_return.abs())
        .max(spec.capital);
    if !improvement.is_finite()
        || (improvement - best.incremental_return).abs() > 2.0 * ROUNDING * scale
    {
        return Err(Error::invalid_input(
            "credit allocation failed the net profit reconciliation",
        ));
    }
    Ok(CreditAllocation {
        as_of: spec.as_of,
        base_currency: spec.base_currency,
        horizon_months: spec.horizon_months,
        capital: spec.capital,
        action: best.action,
        position_id: best.position_id,
        amount: best.amount,
        capacity: best.capacity,
        incremental_return: best.incremental_return,
        binding_limits: best.binding_limits,
        before,
        after,
        alternatives: ranked.collect(),
    })
}
