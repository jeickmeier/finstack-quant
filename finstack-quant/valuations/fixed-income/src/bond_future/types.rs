//! Bond future core types.
//!
//! This module defines the data structures for bond futures, including
//! the deliverable basket, contract specifications, and the main BondFuture type.

use super::pricer::forward_clean_price;
use super::repo_day_count::RepoDayCountWire;
use crate::bond::Bond;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;
use finstack_quant_valuations_core::instruments::MarketDependencies;

mod deliverable_basket_wire {
    use super::DeliverableBond;
    use serde::{Deserialize, Serialize};

    pub(super) fn serialize<S>(value: &[DeliverableBond], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if value.is_empty() {
            return Err(serde::ser::Error::custom(
                "deliverable_basket cannot be empty",
            ));
        }
        value.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<DeliverableBond>, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = Vec::<DeliverableBond>::deserialize(deserializer)?;
        if value.is_empty() {
            return Err(serde::de::Error::custom(
                "deliverable_basket cannot be empty",
            ));
        }
        Ok(value)
    }
}

/// An eligible deliverable: the bond and its conversion factor.
///
/// Pricing consumes the supplied factor and does not recalculate it. Use the
/// factor the exchange publishes for the security and delivery month.
/// [`super::ust_conversion_factor`] reproduces the CME calculation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeliverableBond {
    /// Definition of the deliverable bond. A quoted clean price on the bond is
    /// used as its market price; without one the bond is priced on its curve.
    pub bond: Bond,
    /// Positive conversion factor consumed by the model-price calculation.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub conversion_factor: f64,
}

/// Bond future instrument.
///
/// A standardized contract with a basket of eligible deliverables. The short
/// delivers the cheapest-to-deliver (CTD) bond, which valuation finds from the
/// basket each time. A change in yields can switch it.
///
/// Give the future a one-bond basket to price it as if that bond were
/// delivered.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::DayCount;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
/// use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
/// use finstack_quant_valuations_fixed_income::BondConvention;
/// use finstack_quant_valuations_fixed_income::bond::Bond;
/// use finstack_quant_valuations_fixed_income::bond_future::{BondFuture, DeliverableBond};
/// use time::macros::date;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let note = Bond::with_convention(
///     "91282CJJ1",
///     Money::from((100_000_i64, Currency::USD)),
///     Rate::from_percent(4.5)?,
///     date!(2023 - 11 - 15),
///     date!(2033 - 11 - 15),
///     BondConvention::UsTreasury,
///     "USD-TREASURY",
/// )?;
/// // 10 UST 10Y contracts ($100,000 face each, $1,000 per price point).
/// let future = BondFuture::builder()
///     .id(InstrumentId::new("TYH5"))
///     .terms(ListedFutureTerms::new(
///         10.0,
///         1_000.0,
///         Currency::USD,
///         110.50,
///         date!(2025 - 03 - 20),
///         date!(2025 - 03 - 31),
///         Position::Long,
///     )?)
///     .delivery_start(date!(2025 - 03 - 21))
///     .repo_day_count(DayCount::Act360)
///     .deliverable_basket(vec![DeliverableBond {
///         bond: note,
///         conversion_factor: 0.9013,
///     }])
///     .discount_curve_id(CurveId::new("USD-TREASURY"))
///     .build()?;
/// assert_eq!(future.deliverable_basket.len(), 1);
/// # Ok(())
/// # }
/// ```
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct BondFuture {
    /// Unique identifier for the contract
    pub id: InstrumentId,

    /// Standard listed position and lifecycle terms. `terms.multiplier` is the
    /// currency value of one full price point (per-contract face / 100),
    /// `terms.entry_price` the trade price per 100 face, `terms.last_trading_date`
    /// the last trading day and `terms.settlement_date` the last delivery date.
    pub terms: ListedFutureTerms,

    /// First delivery date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub delivery_start: Date,

    /// Money-market day count of the implied repo rate: `act_360` for USD and
    /// EUR contracts, `act_365f` for GBP contracts.
    #[serde(with = "super::repo_day_count")]
    #[schemars(with = "RepoDayCountWire")]
    pub repo_day_count: DayCount,

    /// Basket of deliverable bonds with conversion factors
    #[serde(with = "deliverable_basket_wire")]
    #[schemars(with = "Vec<DeliverableBond>")]
    #[schemars(length(min = 1))]
    pub deliverable_basket: Vec<DeliverableBond>,

    /// Financing/discount curve identifier.
    ///
    /// Used to carry the deliverable bonds forward to the delivery date (the cost of
    /// financing the position) whenever no explicit [`repo_curve_id`](Self::repo_curve_id)
    /// is set. Must be provisionable as a discount curve in the market context.
    pub discount_curve_id: CurveId,

    /// Optional repo/financing curve identifier.
    ///
    /// Required for model pricing, basis, and implied-repo calculations: the
    /// financing curve must be bound explicitly rather than falling back to
    /// `discount_curve_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_curve_id: Option<CurveId>,

    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and tagging
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(BondFuture);

impl BondFuture {
    /// Create a representative UST 10Y bond future example.
    ///
    /// Long position, 10 contracts ($1M face), with two deliverable notes and
    /// their conversion factors for September 2025.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::types::Rate;
        use finstack_quant_valuations_core::instruments::Position;
        use time::macros::date;

        let note = |id: &str, coupon_percent: f64, issue, maturity| {
            let __issue = issue;
            let __maturity = maturity;
            let __conv: crate::BondConvention = crate::BondConvention::UsTreasury;
            let __rate: finstack_quant_core::types::Rate = Rate::from_percent(coupon_percent)?;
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
                        .id((id).into())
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
                                _ => None,
                            },
                            ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                            ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                            ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                        })
                        .build()
                },
            )
        };
        Self::builder()
            .id(InstrumentId::new("TYU5"))
            .terms(ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                112.25,
                date!(2025 - 09 - 19),
                date!(2025 - 09 - 30),
                Position::Long,
            )?)
            .delivery_start(date!(2025 - 09 - 22))
            .repo_day_count(DayCount::Act360)
            .deliverable_basket(vec![
                DeliverableBond {
                    bond: note(
                        "91282CHT1",
                        3.875,
                        date!(2023 - 08 - 15),
                        date!(2033 - 08 - 15),
                    )?,
                    conversion_factor: 0.8698,
                },
                DeliverableBond {
                    bond: note(
                        "91282CJJ1",
                        4.5,
                        date!(2023 - 11 - 15),
                        date!(2033 - 11 - 15),
                    )?,
                    conversion_factor: 0.9058,
                },
            ])
            .discount_curve_id(CurveId::new("USD-TREASURY"))
            .repo_curve_id(CurveId::new("USD-TREASURY"))
            .build()
    }

    /// Date the deliverables are carried to: the first delivery date, or
    /// `as_of` once the delivery window is open.
    ///
    /// Returns an error if `as_of` is past the delivery window end
    /// (`terms.settlement_date`) instead of substituting `as_of`.
    pub(super) fn model_delivery_date(&self, as_of: Date) -> finstack_quant_core::Result<Date> {
        if as_of > self.terms.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondFuture '{}': valuation date ({as_of}) is after delivery window end ({})",
                self.id, self.terms.settlement_date
            )));
        }
        Ok(self.delivery_start.max(as_of))
    }

    /// Explicit financing curve identifier (`repo_curve_id`).
    ///
    /// Returns an error when `repo_curve_id` is not bound (no implicit
    /// fallback to `discount_curve_id` per Rec 01 §4).
    pub(super) fn financing_curve_id(&self) -> finstack_quant_core::Result<&CurveId> {
        self.repo_curve_id.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "BondFuture '{}': explicit repo_curve_id is required for financing and carry \
                 (no implicit fallback to discount_curve_id)",
                self.id
            ))
        })
    }

    /// Forward clean price of every deliverable at the model delivery date, in
    /// points per 100 face and basket order.
    pub(super) fn forward_clean_prices(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Vec<f64>> {
        let delivery_date = self.model_delivery_date(as_of)?;
        let financing_curve_id = self.financing_curve_id()?;
        self.deliverable_basket
            .iter()
            .map(|deliverable| {
                forward_clean_price(
                    &deliverable.bond,
                    market,
                    as_of,
                    delivery_date,
                    financing_curve_id,
                )
            })
            .collect()
    }

    /// Lowest forward clean price over conversion factor in the basket.
    pub(super) fn lowest_converted_price(&self, forward_clean_prices: &[f64]) -> f64 {
        self.deliverable_basket
            .iter()
            .zip(forward_clean_prices)
            .map(|(deliverable, forward)| forward / deliverable.conversion_factor)
            .fold(f64::INFINITY, f64::min)
    }

    /// Model futures price in points per 100 face: the lowest carry-adjusted
    /// forward clean price at delivery divided by conversion factor over the
    /// deliverable basket.
    ///
    /// At this price delivering the cheapest bond breaks even and every other
    /// bond loses, so no value is given to the seller's delivery options.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the pricing inputs of every
    ///   deliverable and the financing curve (`repo_curve_id`, else
    ///   `discount_curve_id`).
    /// * `as_of` - Valuation date for the spot bond values; each bond is carried
    ///   to `max(delivery_start, as_of)`.
    ///
    /// # Errors
    ///
    /// Returns an error when a deliverable cannot be priced.
    pub fn fair_price(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.lowest_converted_price(&self.forward_clean_prices(market, as_of)?))
    }

    /// Resolve the live quote, model price, or official final settlement price.
    ///
    /// Live contracts use `terms.quoted_price` when supplied and otherwise
    /// [`Self::fair_price`]; after `terms.last_trading_date` the official
    /// `terms.settlement_price` is required.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the deliverables' pricing inputs when a
    ///   live model price is needed.
    /// * `as_of` - Valuation date controlling live versus post-trading state.
    pub fn mark_price(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Validate the BondFuture parameters.
    ///
    /// This method checks the following invariants:
    /// - Exchange-standard delivery window ordering:
    ///   `delivery_start <= terms.settlement_date` and
    ///   `terms.last_trading_date <= terms.settlement_date`
    ///   (supports CME UST / ICE Long Gilt where `delivery_start <= last_trading_date`,
    ///   and Eurex Bund where `delivery_start == settlement_date`)
    /// - The deliverable basket is non-empty, with unique bond identifiers
    /// - Every deliverable is in the contract currency, matures after the last
    ///   delivery date and has a positive conversion factor
    /// - `repo_day_count` is `act_360` or `act_365f`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`](finstack_quant_core::Error::Validation) if any validation fails.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        // Date ordering validation (terms.settlement_date is the delivery window end)
        self.terms.validate()?;
        if self.delivery_start > self.terms.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "delivery_start ({}) must not be after terms.settlement_date ({})",
                self.delivery_start, self.terms.settlement_date
            )));
        }
        if self.terms.last_trading_date > self.terms.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "terms.last_trading_date ({}) must not be after terms.settlement_date ({})",
                self.terms.last_trading_date, self.terms.settlement_date
            )));
        }

        // Deliverable basket validation
        if self.deliverable_basket.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "deliverable_basket cannot be empty".to_string(),
            ));
        }

        let mut seen = std::collections::BTreeSet::new();
        for deliverable in &self.deliverable_basket {
            let bond = &deliverable.bond;
            if !seen.insert(bond.id.as_str()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "deliverable_basket lists bond {} more than once",
                    bond.id
                )));
            }
            if bond.notional.currency() != self.terms.currency {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "deliverable bond {} currency ({}) must match future currency ({})",
                    bond.id,
                    bond.notional.currency(),
                    self.terms.currency
                )));
            }
            if bond.maturity <= self.terms.settlement_date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "deliverable bond {} matures on {}, not after terms.settlement_date ({})",
                    bond.id, bond.maturity, self.terms.settlement_date
                )));
            }
            if !deliverable.conversion_factor.is_finite() || deliverable.conversion_factor <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "conversion_factor must be positive and finite for bond {}, got {}",
                    bond.id, deliverable.conversion_factor
                )));
            }
            let expected_multiplier = bond.notional.amount() / 100.0;
            if (self.terms.multiplier - expected_multiplier).abs()
                > 1e-9 * self.terms.multiplier.max(expected_multiplier).max(1.0)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "terms.multiplier ({}) must equal deliverable bond {} face / 100 ({})",
                    self.terms.multiplier, bond.id, expected_multiplier
                )));
            }
        }

        if !self.terms.entry_price.is_finite() || self.terms.entry_price < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "terms.entry_price must be finite and non-negative, got {}",
                self.terms.entry_price
            )));
        }
        RepoDayCountWire::try_from(self.repo_day_count)?;

        Ok(())
    }
}

// Implement Instrument trait for BondFuture
impl finstack_quant_valuations_core::instruments::Instrument for BondFuture {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
        crate::FIXED_INCOME
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        BondFuture::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(repo_curve_id) = &self.repo_curve_id {
            // The pricer resolves the financing curve via
            // `MarketContext::get_discount`, so the repo curve is a
            // discount-curve dependency (not a forward curve).
            deps.add_discount_curve(repo_curve_id.clone());
        }
        for deliverable in &self.deliverable_basket {
            deps.merge(
                finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                    &deliverable.bond,
                )?,
            );
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let (npv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        Money::from_model_value(npv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let npv = self
            .terms
            .npv_from_model_price(self.id.as_str(), as_of, || self.fair_price(market, as_of))?;
        Ok((npv, self.terms.currency))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.terms.settlement_date)
    }

    fn projected_fixing_observations(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        horizon: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        if self.terms.quoted_price.is_some() || self.terms.settlement_price.is_some() {
            return Ok(Vec::new());
        }
        let mut observations = Vec::new();
        for deliverable in &self.deliverable_basket {
            observations.extend(
                deliverable
                    .bond
                    .projected_fixing_observations(market, as_of, horizon)?,
            );
        }
        Ok(observations)
    }

    fn period_cash_override(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _start_date: finstack_quant_core::dates::Date,
        end_date: finstack_quant_core::dates::Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        if end_date < self.delivery_start {
            let zero = Money::from((0_i64, base_currency));
            return Ok(Some(finstack_quant_valuations_core::metrics::PeriodCash {
                total: zero,
                income: zero,
            }));
        }
        Ok(None)
    }

    fn theta_observed_state(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if rolled_date > self.terms.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondFuture theta horizon passes delivery window end on {}; use the typed delivery result",
                self.terms.settlement_date
            )));
        }
        Ok(None)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for BondFuture {
    /// Face exposure `terms.contracts × terms.multiplier × 100` in `terms.currency`.
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(Money::new(
            self.terms.contracts * self.terms.multiplier * 100.0,
            self.terms.currency,
        )?))
    }

    fn raw_cashflow_schedule(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        Err(finstack_quant_core::Error::Validation(
            "BondFuture physical delivery cannot be represented as a standalone cashflow schedule; use bond_future::delivery_invoice"
                .to_string(),
        ))
    }
}
