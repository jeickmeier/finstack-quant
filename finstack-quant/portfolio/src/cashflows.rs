//! Portfolio-level cashflow aggregation.
//!
//! Builds a cashflow ladder across all positions, aggregated by payment date
//! and currency from signed canonical instrument schedules. Aggregation is
//! currency-preserving: no implicit FX conversion is applied. Use
//! `PortfolioCashflows::collapse_to_base_by_date_kind` for a base-currency
//! projection that preserves `CFKind` classification.
//!
//! Base-currency collapse uses spot FX at `as_of` for payments on or before
//! the valuation date, and the covered-interest-parity forward
//! `F(T) = S × DF_from(T) / DF_base(T)` for later dates. Missing discount
//! curves or discount factors fail closed.

use crate::Portfolio;
use crate::error::{Error, Result};
use crate::evaluation::try_map_positions;
use crate::types::PositionId;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use std::collections::HashMap;

/// Options for [`aggregate_full_cashflows`].
///
/// The default is fail-closed: any schedule-construction issue aborts the
/// call. Set [`allow_partial`](Self::allow_partial) to keep a partial
/// ladder with those issues recorded on [`PortfolioCashflows::issues`].
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CashflowAggregationOptions {
    /// When `false` (default), a non-empty [`PortfolioCashflows::issues`]
    /// list fails the call. When `true`, remaining positions still
    /// contribute to the ladder and issues are returned on the result.
    pub allow_partial: bool,
}

/// How [`PortfolioCashflows::collapse_to_base_by_date_kind`] converts
/// foreign-currency flows into the reporting currency.
///
/// This is not [`finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate`]:
/// that policy names a spot-equivalent provider lookup on the payment date.
/// Collapse uses spot at `as_of` for due-or-past flows and CIP forwards for
/// later dates.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CashflowFxPolicy {
    /// Spot FX at `as_of` when `payment_date <= as_of`; otherwise the CIP
    /// forward `F(T) = S × DF_from(T) / DF_base(T)`.
    #[default]
    CipForward,
}

/// A position whose instrument could not build its contractual cashflow
/// schedule, so it contributed no classified cashflows to the ladder.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CashflowExtractionIssue {
    /// Position whose cashflow extraction was attempted.
    pub position_id: PositionId,
    /// Underlying instrument identifier.
    pub instrument_id: String,
    /// Underlying instrument type key.
    pub instrument_type: InstrumentType,
    /// Human-readable failure detail.
    pub message: String,
}

/// Per-position cashflow summary, including empty-schedule intent metadata.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct PortfolioCashflowPositionSummary {
    /// Position identifier.
    pub position_id: PositionId,
    /// Underlying instrument identifier.
    pub instrument_id: String,
    /// Underlying instrument type key.
    pub instrument_type: InstrumentType,
    /// Schedule representation carried by the instrument.
    pub representation: CashflowRepresentation,
    /// Number of emitted cash-settlement events after schedule construction.
    pub event_count: usize,
}

/// One scaled portfolio cash settlement derived from an instrument schedule.
///
/// The ladder is a cash view: only cash-settlement rows become events, so PIK
/// capitalization and default write-downs (noncash balance events) are not
/// exported as amounts (record CORE-CONVENTIONS-015 #11).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioCashflowEvent {
    /// Position contributing the event.
    pub position_id: PositionId,
    /// Underlying instrument identifier.
    pub instrument_id: String,
    /// Underlying instrument type key.
    pub instrument_type: InstrumentType,
    /// Payment date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Position-scaled amount.
    pub amount: Money,
    /// Cashflow classification preserved from the instrument schedule.
    pub kind: CFKind,
    /// Optional reset date for floating coupons.
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub reset_date: Option<Date>,
    /// Accrual factor used to compute the event when available.
    pub accrual_factor: f64,
    /// Effective rate used to compute the event when available.
    pub rate: Option<f64>,
}

/// Rich portfolio cashflow ladder preserving event classifications.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioCashflows {
    /// Scaled cashflow events for all supported positions, sorted by payment date.
    pub events: Vec<PortfolioCashflowEvent>,

    /// Per-position event drill-down keyed by position ID.
    pub by_position: IndexMap<PositionId, Vec<PortfolioCashflowEvent>>,

    /// Aggregated totals by date, currency, and `CFKind`.
    #[schemars(
        with = "IndexMap<finstack_quant_core::wire::DateWire, IndexMap<Currency, IndexMap<CFKind, Money>>>"
    )]
    pub by_date: IndexMap<Date, IndexMap<Currency, IndexMap<CFKind, Money>>>,

    /// Metadata for represented positions, including explicit no-residual schedules.
    pub position_summaries: IndexMap<PositionId, PortfolioCashflowPositionSummary>,

    /// Extraction issues for unsupported instruments and provider failures.
    pub issues: Vec<CashflowExtractionIssue>,

    /// FX policy applied by [`Self::collapse_to_base_by_date_kind`].
    ///
    /// Stamped so callers do not infer a spot-on-payment-date conversion from
    /// [`finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate`].
    pub fx_collapse_policy: CashflowFxPolicy,
}

impl PortfolioCashflows {
    /// Collapse classified multi-currency flows into base currency bucketed by
    /// (date, `CFKind`).
    ///
    /// ### FX convention
    ///
    /// Each foreign-currency flow on payment date `T` is converted as:
    ///
    /// - `T <= as_of`: spot FX at `as_of`
    /// - `T > as_of`: CIP forward `F(T) = S × DF_from(T) / DF_base(T)`
    ///
    /// Discount curves are named explicitly by `discount_curves`; a currency
    /// code is never taken as a curve id. A currency without an entry, a
    /// mapped curve missing from `market`, or a missing/zero discount factor
    /// returns an error naming the currency.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the FX matrix and discount curves.
    /// * `base_currency` - Reporting currency for the collapsed ladder.
    /// * `as_of` - Valuation date for spot FX and as the start of each
    ///   discount-factor interval.
    /// * `discount_curves` - `Currency → CurveId` map naming each currency's
    ///   discount curve in `market`. Every foreign currency with a flow after
    ///   `as_of`, and `base_currency` alongside it, needs an entry; a ladder
    ///   whose foreign flows are all on or before `as_of` (spot only) may
    ///   pass an empty map.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if a flow amount's currency disagrees
    /// with its bucket, or returns an error when FX conversion, discount-curve
    /// resolution, or monetary aggregation fails.
    pub fn collapse_to_base_by_date_kind(
        &self,
        market: &MarketContext,
        base_currency: Currency,
        as_of: Date,
        discount_curves: &HashMap<Currency, CurveId>,
    ) -> Result<IndexMap<Date, IndexMap<CFKind, Money>>> {
        let mut by_date_base: IndexMap<Date, IndexMap<CFKind, Money>> = IndexMap::new();

        for (date, per_currency) in &self.by_date {
            let mut per_kind_terms: IndexMap<CFKind, Vec<Money>> = IndexMap::new();

            for (bucket_currency, per_kind) in per_currency {
                for (kind, money) in per_kind {
                    validate_bucket_currency(*date, *bucket_currency, *kind, *money)?;
                    let converted = convert_money_to_base_on_date(
                        *money,
                        *date,
                        market,
                        base_currency,
                        as_of,
                        discount_curves,
                    )?;
                    per_kind_terms.entry(*kind).or_default().push(converted);
                }
            }

            if !per_kind_terms.is_empty() {
                let mut per_kind_base = IndexMap::with_capacity(per_kind_terms.len());
                for (kind, terms) in per_kind_terms {
                    let total = Money::zero(base_currency)
                        .checked_sum(terms)
                        .map_err(Error::Core)?;
                    per_kind_base.insert(kind, total);
                }
                by_date_base.insert(*date, per_kind_base);
            }
        }

        Ok(by_date_base)
    }

    /// Net same-currency cashflow amounts across kinds for each payment date.
    ///
    /// Dates with no flows in `currency` are omitted. Kind buckets for
    /// `currency` are summed with exact multi-term [`Money::checked_sum`] before
    /// converting each date's net total to `f64`.
    ///
    /// # Arguments
    ///
    /// * `currency` - ISO currency whose kind buckets are summed at each date.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if a flow amount's currency disagrees
    /// with its bucket, including buckets outside the requested currency.
    /// Returns [`Error::Core`] if summing the kind buckets for a date overflows
    /// exact [`Money`] representation.
    pub fn net_in_currency_by_date(&self, currency: Currency) -> Result<Vec<(Date, f64)>> {
        let mut rows = Vec::new();
        for (date, per_currency) in &self.by_date {
            for (bucket_currency, per_kind) in per_currency {
                for (kind, money) in per_kind {
                    validate_bucket_currency(*date, *bucket_currency, *kind, *money)?;
                }
                if *bucket_currency == currency && !per_kind.is_empty() {
                    let total = Money::zero(currency)
                        .checked_sum(per_kind.values().copied())
                        .map_err(Error::Core)?;
                    rows.push((*date, total.amount()));
                }
            }
        }
        Ok(rows)
    }
}

fn validate_bucket_currency(
    date: Date,
    bucket_currency: Currency,
    kind: CFKind,
    money: Money,
) -> Result<()> {
    if money.currency() != bucket_currency {
        return Err(Error::invalid_input(format!(
            "cashflow money at '{date}/{bucket_currency}/{kind}' has currency {}, expected {bucket_currency}",
            money.currency()
        )));
    }
    Ok(())
}

/// Aggregate contractual portfolio cashflows while preserving `CFKind` classification.
///
/// The ladder is a cash view: only cash-settlement rows become events; PIK
/// capitalization and default write-downs are noncash balance events and are
/// not exported as amounts (record CORE-CONVENTIONS-015 #11).
///
/// Successful positions contribute scaled events, deterministic date/currency/
/// kind aggregates, and per-position summaries. A position whose instrument
/// cannot build a contractual schedule is recorded as a [`CashflowExtractionIssue`].
/// By default those issues fail the call; pass
/// [`CashflowAggregationOptions::allow_partial`] to keep the partial ladder.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] when `options.allow_partial` is `false`
/// (the default) and at least one position failed schedule construction.
/// Returns [`Error::Core`] if position scaling fails (for example, monetary
/// overflow or a [`PositionUnit::Notional`](crate::position::PositionUnit::Notional)
/// currency mismatch) — scaling failures always abort even when
/// `options.allow_partial` is `true` — or if successful same-date,
/// same-currency, same-kind amounts cannot be added.
///
/// # Arguments
///
/// * `portfolio` - Portfolio whose position quantities scale contractual
///   instrument cashflows and whose `as_of` date anchors schedule generation.
/// * `market` - Market data used by instruments that require it to construct
///   contractual schedules, such as floating-rate or indexed cashflows.
/// * `cutoff` - First payment date to consider in the source schedule, independent of
///   the portfolio valuation date used for market data and schedule generation.
/// * `include_cutoff` - Include payments exactly on `cutoff` when true, otherwise
///   select only later settlements.
/// * `options` - Fail-closed vs partial-ladder policy. Default
///   [`CashflowAggregationOptions::default`] rejects a non-empty `issues`
///   list; `allow_partial` keeps those issues on the result.
pub fn aggregate_full_cashflows(
    portfolio: &Portfolio,
    market: &MarketContext,
    cutoff: Date,
    include_cutoff: bool,
    options: &CashflowAggregationOptions,
) -> Result<PortfolioCashflows> {
    enum PositionCashflowOutcome {
        Extracted {
            representation: CashflowRepresentation,
            events: Vec<PortfolioCashflowEvent>,
        },
        ScheduleFailed(finstack_quant_core::Error),
    }

    struct PositionCashflowResult {
        position_id: PositionId,
        instrument_id: String,
        instrument_type: InstrumentType,
        outcome: PositionCashflowOutcome,
    }

    let schedule_position =
        |position: &crate::position::Position| -> Result<PositionCashflowResult> {
            let instrument_id = position.instrument.id().to_string();
            let instrument_type = position.instrument.key();
            let outcome = match position
                .instrument
                .cashflow_schedule(market, portfolio.as_of)
            {
                Ok(schedule) => {
                    let events = schedule
                        .settlement_rows(cutoff, include_cutoff)?
                        .map(|flow| {
                            Ok(PortfolioCashflowEvent {
                                position_id: position.position_id.clone(),
                                instrument_id: instrument_id.clone(),
                                instrument_type,
                                date: flow.get_date(),
                                amount: position.scale_value(flow.get_amount())?,
                                kind: flow.get_kind(),
                                reset_date: flow.get_reset_date(),
                                accrual_factor: flow.get_accrual_factor(),
                                rate: flow.get_rate(),
                            })
                        })
                        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
                    PositionCashflowOutcome::Extracted {
                        representation: schedule.get_meta().representation,
                        events,
                    }
                }
                Err(err) => PositionCashflowOutcome::ScheduleFailed(err),
            };
            Ok(PositionCashflowResult {
                position_id: position.position_id.clone(),
                instrument_id,
                instrument_type,
                outcome,
            })
        };

    let per_position = try_map_positions(portfolio.positions(), schedule_position)?;

    let mut events = Vec::new();
    let mut by_position: IndexMap<PositionId, Vec<PortfolioCashflowEvent>> = IndexMap::new();
    let mut position_summaries: IndexMap<PositionId, PortfolioCashflowPositionSummary> =
        IndexMap::new();
    let mut issues = Vec::new();

    for result in per_position {
        match result.outcome {
            PositionCashflowOutcome::Extracted {
                representation,
                events: position_events,
            } => {
                let event_count = position_events.len();
                events.extend(position_events.iter().cloned());
                by_position.insert(result.position_id.clone(), position_events);
                position_summaries.insert(
                    result.position_id.clone(),
                    PortfolioCashflowPositionSummary {
                        position_id: result.position_id.clone(),
                        instrument_id: result.instrument_id.clone(),
                        instrument_type: result.instrument_type,
                        representation,
                        event_count,
                    },
                );
            }
            PositionCashflowOutcome::ScheduleFailed(err) => {
                tracing::warn!(
                    position_id = %result.position_id,
                    instrument_id = %result.instrument_id,
                    instrument_type = %result.instrument_type,
                    error = %err,
                    "Skipping position during portfolio cashflow aggregation because contractual cashflows could not be built"
                );
                issues.push(CashflowExtractionIssue {
                    position_id: result.position_id,
                    instrument_id: result.instrument_id,
                    instrument_type: result.instrument_type,
                    message: err.to_string(),
                });
            }
        }
    }

    if !options.allow_partial && !issues.is_empty() {
        let detail = issues
            .iter()
            .map(|issue| format!("{}: {}", issue.position_id, issue.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(Error::invalid_input(format!(
            "cashflow extraction failed for {} position(s); \
             set CashflowAggregationOptions.allow_partial to keep a partial ladder: {detail}",
            issues.len()
        )));
    }

    events.sort_by_key(|event| event.date);

    let mut by_date_terms: IndexMap<Date, IndexMap<Currency, IndexMap<CFKind, Vec<Money>>>> =
        IndexMap::new();
    for event in &events {
        by_date_terms
            .entry(event.date)
            .or_default()
            .entry(event.amount.currency())
            .or_default()
            .entry(event.kind)
            .or_default()
            .push(event.amount);
    }

    let mut by_date: IndexMap<Date, IndexMap<Currency, IndexMap<CFKind, Money>>> =
        IndexMap::with_capacity(by_date_terms.len());
    for (date, per_currency_terms) in by_date_terms {
        let mut per_currency = IndexMap::with_capacity(per_currency_terms.len());
        for (currency, per_kind_terms) in per_currency_terms {
            let mut per_kind = IndexMap::with_capacity(per_kind_terms.len());
            for (kind, terms) in per_kind_terms {
                let total = Money::zero(currency)
                    .checked_sum(terms)
                    .map_err(Error::Core)?;
                per_kind.insert(kind, total);
            }
            per_currency.insert(currency, per_kind);
        }
        by_date.insert(date, per_currency);
    }

    Ok(PortfolioCashflows {
        events,
        by_position,
        by_date,
        position_summaries,
        issues,
        fx_collapse_policy: CashflowFxPolicy::CipForward,
    })
}

/// Convert one dated cashflow into the requested base currency.
fn convert_money_to_base_on_date(
    money: Money,
    payment_date: Date,
    market: &MarketContext,
    base_currency: Currency,
    as_of: Date,
    discount_curves: &HashMap<Currency, CurveId>,
) -> Result<Money> {
    crate::fx::convert_to_base_forward(
        money,
        as_of,
        payment_date,
        market,
        base_currency,
        discount_curves,
    )
    .map_err(|e| match e {
        // Pin the valuation date onto the FX failure: CIP and spot both look
        // up the matrix at `as_of`, not at the payment date.
        Error::FxConversionFailed { from, to } => Error::MissingMarketData(format!(
            "no FX rate for {from}/{to} at cashflow as-of {as_of}"
        )),
        other => other,
    })
}
