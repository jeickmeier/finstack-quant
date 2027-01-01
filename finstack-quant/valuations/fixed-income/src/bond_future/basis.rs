//! Basis, implied repo and cheapest-to-deliver ranking of a futures basket.

use super::BondFuture;
use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides;
use crate::bond::pricing::settlement::{
    QuoteDateContext, model_dirty_at_quote_date, settlement_accrual,
};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::Instrument;
use serde::{Deserialize, Serialize};

/// Delivery economics of one deliverable bond: a row of a [`BondFutureBasis`].
///
/// Every price is in points per 100 face of the bond.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BondFutureBasisRow {
    /// Identifier of the deliverable bond.
    pub bond_id: String,
    /// Clean price on the bond's settlement date: its quote, or the model price
    /// without one.
    pub clean_price: f64,
    /// `clean_price` plus accrued interest on the settlement date.
    pub dirty_price: f64,
    /// Conversion factor of the bond for the contract.
    pub conversion_factor: f64,
    /// Cash the seller receives for delivering the bond: futures price times
    /// `conversion_factor`, plus accrued interest on the delivery date.
    pub invoice_price: f64,
    /// `clean_price` less futures price times `conversion_factor`.
    pub gross_basis: f64,
    /// Coupon income less financing cost of holding the bond to delivery, on
    /// the future's financing curve: `clean_price` less the forward clean price.
    pub carry: f64,
    /// `gross_basis` less `carry`, valued on the delivery date: what delivering
    /// this bond costs after financing. Zero for the cheapest bond at the
    /// model futures price.
    pub net_basis: f64,
    /// Implied repo rate: the simple annual rate, as a decimal on the
    /// contract's repo day count, at which buying the bond at `dirty_price` and
    /// delivering it for `invoice_price` breaks even. `None` when delivery is
    /// not after the bond's settlement date.
    pub implied_repo: Option<f64>,
    /// Whether this is the cheapest bond to deliver.
    pub is_ctd: bool,
}

/// Every deliverable of a bond future at one futures price, with the cheapest
/// marked; the return value of [`bond_future_basis`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BondFutureBasis {
    /// Identifier of the future.
    pub instrument_id: String,
    /// Valuation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Delivery date every row is carried to: the first delivery date, or
    /// `as_of` once the delivery window is open.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub delivery_date: Date,
    /// Futures price the rows are measured at, in points per 100 face: the
    /// quoted or official settlement price, or the model price without one.
    pub futures_price: f64,
    /// Identifier of the cheapest bond to deliver.
    pub ctd_bond_id: String,
    /// One row per deliverable, in basket order.
    pub rows: Vec<BondFutureBasisRow>,
}

impl BondFutureBasis {
    /// Export one row per deliverable, in basket order, as a [`TableEnvelope`].
    ///
    /// Columns: `bond_id` (string), `clean_price`, `dirty_price`,
    /// `conversion_factor`, `invoice_price`, `gross_basis`, `carry` and
    /// `net_basis` (float), `implied_repo` (nullable float, decimal) and
    /// `is_ctd` (bool).
    ///
    /// # Errors
    ///
    /// Returns a validation error if column names or row counts are inconsistent.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.rows;
        let float = |name: &str, value: fn(&BondFutureBasisRow) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::Float64(rows.iter().map(value).collect()),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "bond_id",
                    TableColumnData::String(rows.iter().map(|r| r.bond_id.clone()).collect()),
                ),
                float("clean_price", |r| r.clean_price),
                float("dirty_price", |r| r.dirty_price),
                float("conversion_factor", |r| r.conversion_factor),
                float("invoice_price", |r| r.invoice_price),
                float("gross_basis", |r| r.gross_basis),
                float("carry", |r| r.carry),
                float("net_basis", |r| r.net_basis),
                TableColumn::new(
                    "implied_repo",
                    TableColumnData::NullableFloat64(rows.iter().map(|r| r.implied_repo).collect()),
                ),
                TableColumn::new(
                    "is_ctd",
                    TableColumnData::Boolean(rows.iter().map(|r| r.is_ctd).collect()),
                ),
            ],
            Default::default(),
        )
    }
}

/// Basis, carry and implied repo of every deliverable, with the cheapest marked.
///
/// The cheapest bond to deliver has the highest implied repo rate `r`, the
/// market convention (Burghardt, Belton, Lane and Papa, *The Treasury Bond
/// Basis*):
///
/// ```text
/// dirty × (1 + r·t) = invoice + Σ coupon_j × (1 + r·t_j)
/// ```
///
/// `t` is the time from the bond's settlement date to delivery and `t_j` the
/// time from coupon `j` to delivery, on [`BondFuture::repo_day_count`]. A coupon
/// received before delivery is therefore reinvested at the implied repo rate
/// itself. When delivery is not after settlement there is no rate, and the
/// cheapest bond has the lowest net basis per unit of its dirty price.
///
/// # Arguments
///
/// * `future` - Bond future whose basket is ranked. Its quoted or official
///   price is used when it has one, otherwise the model price.
/// * `market` - Market context with the inputs of every deliverable bond and
///   the financing curve (`repo_curve_id`, else `discount_curve_id`).
/// * `as_of` - Valuation date. Each bond settles on its own convention.
///
/// # Returns
///
/// A [`BondFutureBasis`] with one row per deliverable in basket order.
///
/// # Errors
///
/// Returns an error when a bond cannot be priced, a curve is missing, or the
/// contract has stopped trading and has no settlement price.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::DayCount;
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_core::market_data::term_structures::DiscountCurve;
/// use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
/// use finstack_quant_valuations_fixed_income::bond_future::{BondFuture, bond_future_basis};
/// use time::macros::date;
///
/// let as_of = date!(2025 - 07 - 15);
/// let curve = DiscountCurve::builder("USD-TREASURY")
///     .base_date(as_of)
///     .day_count(DayCount::Act365F)
///     .knots([(0.0, 1.0), (10.0, 0.67)])
///     .interp(InterpStyle::LogLinear)
///     .extrapolation(ExtrapolationPolicy::Extend)
///     .build()?;
/// let market = MarketContext::new().insert(curve)?;
///
/// let basis = bond_future_basis(&BondFuture::example()?, &market, as_of)?;
/// assert_eq!(basis.rows.iter().filter(|row| row.is_ctd).count(), 1);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn bond_future_basis(
    future: &BondFuture,
    market: &MarketContext,
    as_of: Date,
) -> Result<BondFutureBasis> {
    let delivery_date = future.model_delivery_date(as_of)?;
    let disc = market.get_discount(future.financing_curve_id()?)?;
    let mut rows = Vec::with_capacity(future.deliverable_basket.len());
    let mut forwards = Vec::with_capacity(future.deliverable_basket.len());
    let mut held_bonds = Vec::with_capacity(future.deliverable_basket.len());
    for deliverable in &future.deliverable_basket {
        let held = HeldBond::new(&deliverable.bond, market, as_of, delivery_date)?;
        let forward_clean =
            held.forward_clean_price(disc.as_ref(), delivery_date, deliverable.bond.id.as_str())?;
        forwards.push(forward_clean);
        held_bonds.push(held);
    }
    let futures_price = future.terms.resolve_mark(future.id.as_str(), as_of, || {
        Ok(future.lowest_converted_price(&forwards))
    })?;

    for ((deliverable, held), forward_clean) in future
        .deliverable_basket
        .iter()
        .zip(&held_bonds)
        .zip(&forwards)
    {
        let converted = futures_price * deliverable.conversion_factor;
        let invoice_price = converted + held.accrued_at_delivery;
        let gross_basis = held.clean - converted;
        let carry = held.clean - forward_clean;
        rows.push(BondFutureBasisRow {
            bond_id: deliverable.bond.id.to_string(),
            clean_price: held.clean,
            dirty_price: held.dirty,
            conversion_factor: deliverable.conversion_factor,
            invoice_price,
            gross_basis,
            carry,
            net_basis: gross_basis - carry,
            implied_repo: held.implied_repo(invoice_price, delivery_date, future.repo_day_count)?,
            is_ctd: false,
        });
    }

    let ranked_by_repo = rows.iter().all(|row| row.implied_repo.is_some());
    let score = |row: &BondFutureBasisRow| match row.implied_repo {
        Some(rate) if ranked_by_repo => rate,
        _ => -row.net_basis / row.dirty_price,
    };
    let Some(first) = rows.first() else {
        return Err(Error::Validation(format!(
            "BondFuture '{}': deliverable_basket cannot be empty",
            future.id
        )));
    };
    let mut cheapest = 0;
    let mut best_score = score(first);
    if !best_score.is_finite() {
        return Err(Error::Validation(format!(
            "BondFuture '{}': non-finite CTD score for deliverable '{}'",
            future.id, first.bond_id
        )));
    }
    for (index, row) in rows.iter().enumerate().skip(1) {
        let candidate = score(row);
        if !candidate.is_finite() {
            return Err(Error::Validation(format!(
                "BondFuture '{}': non-finite CTD score for deliverable '{}'",
                future.id, row.bond_id
            )));
        }
        if candidate > best_score {
            cheapest = index;
            best_score = candidate;
        }
    }
    let ctd = &mut rows[cheapest];
    ctd.is_ctd = true;
    let ctd_bond_id = ctd.bond_id.clone();

    Ok(BondFutureBasis {
        instrument_id: future.id.to_string(),
        as_of,
        delivery_date,
        futures_price,
        ctd_bond_id,
        rows,
    })
}

/// Typed physical delivery exchange and invoice breakdown (Rec 01 §6).
///
/// Represents the cash and security transfer upon assigned delivery of a
/// deliverable bond against an official invoice settlement mark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BondFutureDeliveryInvoice {
    /// Future contract identifier.
    pub instrument_id: String,
    /// Delivered bond identifier.
    pub bond_id: String,
    /// Delivery date within the contract delivery window.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub delivery_date: Date,
    /// Position direction (`Long` pays invoice cash and receives the bond;
    /// `Short` receives invoice cash and delivers the bond).
    pub position: finstack_quant_valuations_core::instruments::Position,
    /// Face amount delivered, in contract currency.
    pub delivered_face: f64,
    /// Official invoice settlement price in points per 100 face.
    pub invoice_mark: f64,
    /// Conversion factor applied to the delivered bond.
    pub conversion_factor: f64,
    /// Unrounded clean invoice component (`delivered_face / 100 * invoice_mark * CF`).
    pub clean_invoice_raw: f64,
    /// Clean invoice component rounded half-up to cents (CBOT rulebook rounding).
    pub clean_invoice_rounded: f64,
    /// Contractual accrued interest on `delivered_face` at `delivery_date`.
    pub delivery_accrued: f64,
    /// Total invoice cash (`clean_invoice_rounded + delivery_accrued`).
    pub total_invoice: f64,
    /// Signed cash flow from the position holder's perspective (`-total_invoice`
    /// for long, `+total_invoice` for short).
    pub holder_cash_flow: f64,
    /// Signed face received/delivered from the holder's perspective
    /// (`+delivered_face` for long, `-delivered_face` for short).
    pub holder_security_face: f64,
}

/// Compute the typed physical delivery invoice for an assigned deliverable bond.
///
/// Follows the CME/CBOT per-100 invoice rule (Rec 01 §6):
/// `clean_invoice_raw = (delivered_face / 100) * invoice_mark * CF`, rounded
/// half-up to 2 decimal places before adding contractual delivery accrued.
///
/// # Arguments
///
/// * `future` - Bond future contract governing the delivery window and basket.
/// * `bond_id` - Identifier of the assigned eligible bond in the basket.
/// * `invoice_mark` - Official settlement price in points per 100 face.
/// * `delivered_face` - Face amount delivered, finite and strictly positive.
/// * `delivery_date` - Actual delivery date within `[delivery_start, terms.settlement_date]`.
/// * `market` - Market context used to resolve the bond's schedule and delivery accrued.
/// * `as_of` - Valuation/information date for schedule resolution.
///
/// # Errors
///
/// Returns an error if `bond_id` is not in the basket, `delivery_date` is
/// outside the delivery window, inputs are non-finite or non-positive, or
/// accrual resolution fails.
pub fn delivery_invoice(
    future: &BondFuture,
    bond_id: &str,
    invoice_mark: f64,
    delivered_face: f64,
    delivery_date: Date,
    market: &MarketContext,
    as_of: Date,
) -> Result<BondFutureDeliveryInvoice> {
    if !invoice_mark.is_finite() || invoice_mark <= 0.0 {
        return Err(Error::Validation(format!(
            "invoice_mark must be finite and positive, got {invoice_mark}"
        )));
    }
    if !delivered_face.is_finite() || delivered_face <= 0.0 {
        return Err(Error::Validation(format!(
            "delivered_face must be finite and positive, got {delivered_face}"
        )));
    }
    if delivery_date < future.delivery_start || delivery_date > future.terms.settlement_date {
        return Err(Error::Validation(format!(
            "delivery_date ({delivery_date}) must lie within [{}, {}]",
            future.delivery_start, future.terms.settlement_date
        )));
    }
    let deliverable = future
        .deliverable_basket
        .iter()
        .find(|d| d.bond.id.as_str() == bond_id)
        .ok_or_else(|| {
            Error::Validation(format!(
                "BondFuture '{}': bond '{bond_id}' is not in deliverable_basket",
                future.id
            ))
        })?;
    let bond = &deliverable.bond;
    let cf = deliverable.conversion_factor;
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    let bond_accrued = settlement_accrual(
        &schedule,
        delivery_date,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule)?,
    )?
    .amount();
    let delivery_accrued = bond_accrued * (delivered_face / bond.notional.amount());
    let clean_invoice_raw = (delivered_face / 100.0) * invoice_mark * cf;
    let clean_invoice_rounded = {
        use rust_decimal::prelude::ToPrimitive;
        use rust_decimal::{Decimal, RoundingStrategy};
        let dec = Decimal::try_from(clean_invoice_raw).map_err(|_| {
            Error::Validation(format!(
                "clean_invoice_raw ({clean_invoice_raw}) cannot be represented as Decimal"
            ))
        })?;
        dec.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
            .to_f64()
            .ok_or_else(|| {
                Error::Validation(format!(
                    "rounded clean invoice ({dec}) cannot be represented as f64"
                ))
            })?
    };
    let total_invoice = clean_invoice_rounded + delivery_accrued;
    let sign = match future.terms.position {
        finstack_quant_valuations_core::instruments::Position::Long => 1.0,
        finstack_quant_valuations_core::instruments::Position::Short => -1.0,
        _ => {
            return Err(Error::Validation(format!(
                "BondFuture '{}': unsupported position variant {:?}",
                future.id, future.terms.position
            )));
        }
    };
    Ok(BondFutureDeliveryInvoice {
        instrument_id: future.id.to_string(),
        bond_id: bond.id.to_string(),
        delivery_date,
        position: future.terms.position,
        delivered_face,
        invoice_mark,
        conversion_factor: cf,
        clean_invoice_raw,
        clean_invoice_rounded,
        delivery_accrued,
        total_invoice,
        holder_cash_flow: -sign * total_invoice,
        holder_security_face: sign * delivered_face,
    })
}

/// A deliverable bought for regular settlement and held to delivery, in points
/// per 100 face.
pub(super) struct HeldBond {
    pub(super) settlement: Date,
    pub(super) clean: f64,
    pub(super) dirty: f64,
    pub(super) accrued_at_delivery: f64,
    /// Cash the buyer receives after settlement and up to delivery.
    pub(super) receipts: Vec<(Date, f64)>,
}

impl HeldBond {
    pub(super) fn new(
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
        delivery: Date,
    ) -> Result<Self> {
        let per_100 = 100.0 / bond.notional.amount();
        let schedule = bond.full_cashflow_schedule(market, as_of)?;
        let quote = QuoteDateContext::from_schedule(bond, &schedule, as_of)?;
        let settlement = quote.quote_date;
        let accrued_at_delivery = settlement_accrual(
            &schedule,
            delivery,
            bond.notional.currency(),
            &bond.first_ex_dates(&schedule)?,
        )?
        .amount();
        let ex_coupon = bond.ex_terms();
        // Phase-aware retained claims (Rec 01 §4): exact difference between what
        // the buyer settling at `settlement` receives and what the futures receiver
        // taking delivery at `delivery` receives (handles same-day boundaries and
        // ex-dividend coupons paid after delivery that remain with the seller).
        let receipts = if delivery > settlement {
            let mut retained = Vec::new();
            for cf in schedule.get_flows() {
                let buyer_at_settlement = cf.get_date() > settlement
                    && Bond::entitled_cashflow(cf, ex_coupon, settlement)?;
                let buyer_at_delivery =
                    cf.get_date() > delivery && Bond::entitled_cashflow(cf, ex_coupon, delivery)?;
                if buyer_at_settlement && !buyer_at_delivery {
                    retained.push((cf.get_date(), cf.get_amount().amount() * per_100));
                }
            }
            retained
        } else {
            Vec::new()
        };
        let cached_bond = (!bond.has_custom_cashflows() && bond.cached_schedule.is_none())
            .then(|| bond.clone().with_cached_schedule(schedule));
        let flow_bond = cached_bond.as_ref().unwrap_or(bond);
        let dirty = match settlement_dirty_from_quote_overrides(
            bond,
            market,
            as_of,
            bond.default_model(),
            None,
        )? {
            Some(dirty) => dirty,
            None => {
                // Option-bearing bonds reject custom_cashflows in tree/LSMC engines.
                let value_bond = if bond.has_exercise_rights() {
                    bond
                } else {
                    flow_bond
                };
                model_dirty_at_quote_date(
                    bond,
                    market,
                    as_of,
                    settlement,
                    value_bond.value(market, as_of)?.amount(),
                )?
            }
        };
        Ok(Self {
            settlement,
            clean: (dirty - quote.accrued_at_quote_date()?) * per_100,
            dirty: dirty * per_100,
            accrued_at_delivery: accrued_at_delivery * per_100,
            receipts,
        })
    }

    /// Forward clean price of this held bond on `delivery`, in points per 100
    /// face, carried from `self.settlement` on `disc`.
    pub(super) fn forward_clean_price(
        &self,
        disc: &dyn finstack_quant_core::market_data::traits::Discounting,
        delivery: Date,
        bond_id: &str,
    ) -> Result<f64> {
        use finstack_quant_core::math::summation::NeumaierAccumulator;

        let mut pv_interim = NeumaierAccumulator::new();
        for (date, amount) in &self.receipts {
            let df = disc.df_between_dates(self.settlement, *date)?;
            pv_interim.add(*amount * df)?;
        }
        let df_to_delivery = disc.df_between_dates(self.settlement, delivery)?;
        if !df_to_delivery.is_finite() || df_to_delivery <= 0.0 {
            return Err(Error::Validation(format!(
                "discount factor from settlement ({}) to delivery ({delivery}) must be positive \
                 and finite to compute the forward price of bond '{bond_id}', got {df_to_delivery}",
                self.settlement
            )));
        }
        let forward_dirty = (self.dirty - pv_interim.get_total()?) / df_to_delivery;
        Ok(forward_dirty - self.accrued_at_delivery)
    }

    pub(super) fn implied_repo(
        &self,
        invoice: f64,
        delivery: Date,
        day_count: DayCount,
    ) -> Result<Option<f64>> {
        if delivery <= self.settlement {
            return Ok(None);
        }
        let signed_years_to_delivery = |start: Date| -> Result<f64> {
            if start <= delivery {
                day_count.year_fraction(start, delivery, DayCountContext::default())
            } else {
                Ok(-day_count.year_fraction(delivery, start, DayCountContext::default())?)
            }
        };
        let mut gain = invoice - self.dirty;
        let mut financed = self.dirty * signed_years_to_delivery(self.settlement)?;
        for (date, amount) in &self.receipts {
            gain += amount;
            financed -= amount * signed_years_to_delivery(*date)?;
        }
        if !financed.is_finite() || financed <= 0.0 {
            return Ok(None);
        }
        let rate = gain / financed;
        if !rate.is_finite() {
            return Ok(None);
        }
        Ok(Some(rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn implied_repo_returns_none_when_financed_is_non_positive() {
        let held = HeldBond {
            settlement: date!(2025 - 01 - 02),
            clean: 10.0,
            dirty: 10.0,
            accrued_at_delivery: 0.0,
            receipts: vec![(date!(2025 - 01 - 03), 20.0)],
        };
        assert_eq!(
            held.implied_repo(10.0, date!(2025 - 04 - 02), DayCount::Act360)
                .expect("ok"),
            None
        );
    }

    /// CBOT rulebook example (Rec 01): 100,000 face, 100 + 25.5/32 points,
    /// CF = 0.9633 -> raw clean invoice 97,097.6296875, rounded 97,097.63.
    #[test]
    fn delivery_invoice_reproduces_cbot_rule_example() {
        use crate::bond_future::{BondFuture, DeliverableBond};
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
        use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};

        let bond = {
            let __issue = date!(2023 - 01 - 15);
            let __maturity = date!(2033 - 01 - 15);
            let __conv: crate::BondConvention = crate::BondConvention::UsTreasury;
            let __rate: finstack_quant_core::types::Rate = Rate::from_percent(4.0).expect("rate");
            finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(
                |__dec_rate| {
                    let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: __conv.frequency(),
                            day_count: __conv.day_count(),
                            business_day_convention: __conv.business_day_convention(),
                            calendar_id: Some(
                                __conv
                                    .calendar_id()
                                    .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                                    .into(),
                            ),
                            stub: __conv.stub_convention(),
                            grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue)
                                == __issue
                                && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                                    == __maturity
                            {
                                finstack_quant_core::dates::GridMode::EndOfMonth
                            } else {
                                finstack_quant_core::dates::GridMode::Natural
                            },
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )?;
                    crate::bond::Bond::builder()
                        .id("TEST-NOTE".into())
                        .notional(Money::from((100_000_i64, Currency::USD)))
                        .issue_date(__issue)
                        .maturity(__maturity)
                        .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                            finstack_quant_cashflows::builder::FixedCouponSpec {
                                coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                                rate: __dec_rate,
                                schedule: __schedule,
                            },
                        ))
                        .quote_compounding(__conv.quote_compounding())
                        .discount_curve_id("USD-TREASURY".into())
                        .settlement_convention(crate::bond::BondSettlementConvention {
                            settlement_days: __conv.settlement_days(),
                            settlement_calendar_id: match __conv {
                                crate::BondConvention::UsTreasury
                                | crate::BondConvention::UsAgency => Some("ficc_gsd".into()),
                                _ => __conv
                                    .calendar_id()
                                    .map(Into::into)
                                    .or_else(|| Some("weekends_only".into())),
                            },
                            ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                            ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                            ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                        })
                        .build()
                },
            )
        }
        .expect("bond");
        let future = BondFuture::builder()
            .id(InstrumentId::new("TYH5"))
            .terms(
                ListedFutureTerms::new(
                    1.0,
                    1_000.0,
                    Currency::USD,
                    100.0,
                    date!(2025 - 03 - 20),
                    date!(2025 - 03 - 31),
                    Position::Long,
                )
                .expect("terms"),
            )
            .delivery_start(date!(2025 - 03 - 01))
            .repo_day_count(DayCount::Act360)
            .deliverable_basket(vec![DeliverableBond {
                bond,
                conversion_factor: 0.9633,
            }])
            .discount_curve_id(CurveId::new("USD-TREASURY"))
            .repo_curve_id(CurveId::new("USD-REPO"))
            .build()
            .expect("future");

        let inv = delivery_invoice(
            &future,
            "TEST-NOTE",
            100.796_875,
            100_000.0,
            date!(2025 - 03 - 15),
            &MarketContext::new(),
            date!(2025 - 03 - 01),
        )
        .expect("invoice");
        assert!((inv.clean_invoice_raw - 97_097.629_687_5).abs() < 1e-9);
        assert!((inv.clean_invoice_rounded - 97_097.63).abs() < 1e-9);
        assert_eq!(inv.holder_cash_flow, -inv.total_invoice);
        assert_eq!(inv.holder_security_face, 100_000.0);

        // Exact half-cent tie in binary64 (35.855 -> 35.86 half-up, not 35.85).
        let tie = delivery_invoice(
            &future,
            "TEST-NOTE",
            35.855 / 0.9633,
            100.0,
            date!(2025 - 03 - 15),
            &MarketContext::new(),
            date!(2025 - 03 - 01),
        )
        .expect("half-cent tie");
        assert_eq!(tie.clean_invoice_rounded, 35.86);
    }
}
