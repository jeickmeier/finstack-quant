//! Bond future core types.
//!
//! This module defines the data structures for bond futures, including
//! the deliverable basket, contract specifications, and the main BondFuture type.

use super::specs::BondFutureSpecs;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::Date;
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

/// An eligible deliverable and the conversion factor used by pricing.
///
/// Pricing and CTD helpers consume the supplied positive factor; they do not
/// recalculate it. Prefer the exchange-published value for the security and
/// delivery month. For CME/CBOT contracts, callers can use
/// [`super::BondFuturePricer::calculate_conversion_factor`] to calculate a
/// factor and store the result here.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeliverableBond {
    /// Identifier of the deliverable bond
    pub bond_id: InstrumentId,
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
/// chooses the bond to deliver, commonly the cheapest-to-deliver (CTD) bond.
///
/// # Contract Mechanics
///
/// - **Conversion factors**: Supplied per deliverable, preferably from the exchange.
/// - **CTD resolution**: Explicit `ctd_bond_id`, then embedded `ctd_bond.id`,
///   then the sole basket member. A larger basket requires an explicit or embedded CTD.
/// - **CTD analysis**: [`finstack_quant_valuations_core::instruments::Instrument::value`] marks the
///   caller-supplied CTD only; it does not rank the basket. Refresh the CTD
///   selection daily when the basket can switch.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use finstack_quant_valuations_fixed_income::bond_future::{BondFuture, BondFutureSpecs, DeliverableBond};
/// use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
/// use finstack_quant_core::types::Attributes;
/// use time::macros::date;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// // 10 UST 10Y contracts ($100,000 face each, $1,000 per price point).
/// let future = BondFuture::builder()
///     .id(InstrumentId::new("TYH5"))
///     .terms(ListedFutureTerms::new(
///         10.0,
///         1_000.0,
///         Currency::USD,
///         125.50,
///         date!(2025 - 03 - 20),
///         date!(2025 - 03 - 31),
///         Position::Long,
///     )?)
///     .delivery_start(date!(2025 - 03 - 21))
///     .contract_specs(BondFutureSpecs::ust_10y())
///     .deliverable_basket(vec![DeliverableBond {
///         bond_id: InstrumentId::new("US912828XG33"),
///         conversion_factor: 0.8234,
///     }])
///     .discount_curve_id(CurveId::new("USD-TREASURY"))
///     .attributes(Attributes::new())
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

    /// Contract specifications (standard coupon, standard maturity, repo day count)
    pub contract_specs: BondFutureSpecs,

    /// Basket of deliverable bonds with conversion factors
    #[serde(with = "deliverable_basket_wire")]
    #[schemars(with = "Vec<DeliverableBond>")]
    #[schemars(length(min = 1))]
    pub deliverable_basket: Vec<DeliverableBond>,

    /// Selected cheapest-to-deliver (CTD) bond identifier.
    ///
    /// Resolution is deterministic: this explicit identifier takes precedence,
    /// followed by `ctd_bond.id`, then the sole basket member. A larger basket
    /// with neither form of selection fails validation. The resolved identifier
    /// must be in `deliverable_basket`; an embedded bond must have the same ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctd_bond_id: Option<InstrumentId>,

    /// Optional embedded CTD bond definition.
    ///
    /// Model-price and NPV paths require this definition because
    /// `MarketContext` contains market data, not an instrument registry.
    /// Identifier-only CTD analysis and conversion-factor lookup do not require it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub ctd_bond: Option<crate::bond::Bond>,

    /// Financing/discount curve identifier.
    ///
    /// Used to carry the CTD bond forward to the delivery date (the cost of
    /// financing the position) whenever no explicit [`repo_curve_id`](Self::repo_curve_id)
    /// is set. Must be provisionable as a discount curve in the market context.
    pub discount_curve_id: CurveId,

    /// Optional repo/financing curve identifier.
    ///
    /// When set, this curve is used for financing/carry calculations instead
    /// of `discount_curve_id`. This allows capturing repo specials, where
    /// specific collateral (e.g., on-the-run Treasuries) trades at rates
    /// different from the general funding curve.
    ///
    /// If `None`, the `discount_curve_id` is used for financing calculations.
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
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(BondFuture);

impl BondFuture {
    /// Create a representative UST 10Y bond future example.
    ///
    /// Long position, 10 contracts ($1M face), 2 deliverable bonds
    /// with published conversion factors.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_valuations_core::instruments::Position;

        let last_trading_date = time::macros::date!(2025 - 09 - 19);
        let delivery_start = time::macros::date!(2025 - 09 - 22);
        let last_delivery_date = time::macros::date!(2025 - 09 - 30);

        let bond1_id = InstrumentId::new("US91282CJL54");
        let bond2_id = InstrumentId::new("US91282CHT18");

        Self::builder()
            .id(InstrumentId::new("TYU5"))
            .terms(ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                112.25,
                last_trading_date,
                last_delivery_date,
                Position::Long,
            )?)
            .delivery_start(delivery_start)
            .contract_specs(BondFutureSpecs::ust_10y())
            .deliverable_basket(vec![
                DeliverableBond {
                    bond_id: bond1_id.clone(),
                    conversion_factor: 0.8234,
                },
                DeliverableBond {
                    bond_id: bond2_id,
                    conversion_factor: 0.7915,
                },
            ])
            .ctd_bond_id(bond1_id)
            .discount_curve_id(CurveId::new("USD-TREASURY"))
            .build()
    }

    fn resolve_ctd_bond_id(&self) -> finstack_quant_core::Result<InstrumentId> {
        if let Some(id) = &self.ctd_bond_id {
            return Ok(id.clone());
        }
        if let Some(ctd_bond) = &self.ctd_bond {
            return Ok(ctd_bond.id.clone());
        }
        if self.deliverable_basket.len() == 1 {
            return Ok(self.deliverable_basket[0].bond_id.clone());
        }
        Err(finstack_quant_core::Error::Validation(
            "ctd_bond_id is required when deliverable_basket has multiple bonds and no ctd_bond is embedded"
                .to_string(),
        ))
    }

    /// Conversion factor of a basket member, looked up by bond identifier.
    fn conversion_factor_for(&self, bond_id: &InstrumentId) -> finstack_quant_core::Result<f64> {
        self.deliverable_basket
            .iter()
            .find(|deliverable| deliverable.bond_id == *bond_id)
            .map(|deliverable| deliverable.conversion_factor)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "BondFuture '{}': bond {} is not in deliverable_basket",
                    self.id.as_str(),
                    bond_id.as_str()
                ))
            })
    }

    /// Embedded CTD bond and its basket conversion factor.
    fn embedded_ctd(&self) -> finstack_quant_core::Result<(&crate::bond::Bond, f64)> {
        let ctd_bond_id = self.resolve_ctd_bond_id()?;
        let ctd_bond = self.ctd_bond.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "BondFuture '{}' requires an embedded ctd_bond to price (resolved ctd_bond_id={}). \
Provide it at construction time via BondFutureBuilder::ctd_bond(...) or by using a constructor that embeds the CTD bond.",
                self.id.as_str(),
                ctd_bond_id.as_str()
            ))
        })?;
        if ctd_bond.id != ctd_bond_id {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondFuture '{}': ctd_bond.id ({}) must match ctd_bond_id ({})",
                self.id.as_str(),
                ctd_bond.id.as_str(),
                ctd_bond_id.as_str()
            )));
        }
        if ctd_bond.notional.currency() != self.terms.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondFuture '{}': ctd_bond currency ({}) must match contract currency ({})",
                self.id.as_str(),
                ctd_bond.notional.currency(),
                self.terms.currency
            )));
        }
        let factor = self.conversion_factor_for(&ctd_bond_id)?;
        if !factor.is_finite() || factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondFuture '{}': conversion_factor must be positive and finite, got {factor}",
                self.id.as_str()
            )));
        }
        Ok((ctd_bond, factor))
    }

    /// Model futures price in points per 100 face: the carry-adjusted forward
    /// clean price of the embedded CTD bond at delivery divided by its
    /// conversion factor.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the CTD pricing inputs and the
    ///   financing curve (`repo_curve_id`, else `discount_curve_id`).
    /// * `as_of` - Valuation date for the spot CTD value; the CTD is carried to
    ///   `max(delivery_start, as_of)`.
    ///
    /// # Errors
    ///
    /// Returns an error when no CTD bond is embedded or CTD pricing fails.
    pub fn fair_price(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let (ctd_bond, conversion_factor) = self.embedded_ctd()?;
        super::pricer::BondFuturePricer::fair_price_for_future(
            self,
            ctd_bond,
            conversion_factor,
            market,
            as_of,
        )
    }

    /// Resolve the live quote, model price, or official final settlement price.
    ///
    /// Live contracts use `terms.terms.entry_price` when supplied and otherwise
    /// [`Self::fair_price`]; after `terms.last_trading_date` the official
    /// `terms.settlement_price` is required.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the CTD pricing inputs when a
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

    /// Conversion factor of the resolved cheapest-to-deliver bond.
    ///
    /// Resolves the CTD as documented on [`Self::ctd_bond_id`] and returns its
    /// basket conversion factor.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the CTD cannot be resolved or is not a
    /// member of `deliverable_basket`.
    pub(crate) fn ctd_conversion_factor(&self) -> finstack_quant_core::Result<f64> {
        self.conversion_factor_for(&self.resolve_ctd_bond_id()?)
    }

    /// Validate the BondFuture parameters.
    ///
    /// This method checks the following invariants:
    /// - Exchange-standard delivery window ordering:
    ///   `delivery_start <= terms.settlement_date` and
    ///   `terms.last_trading_date <= terms.settlement_date`
    ///   (supports CME UST / ICE Long Gilt where `delivery_start <= last_trading_date`,
    ///   and Eurex Bund where `delivery_start == settlement_date`)
    /// - Deliverable basket is non-empty
    /// - CTD bond exists in deliverable basket and any embedded CTD matches ID and currency
    /// - All conversion factors and contract specifications are valid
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

        // CTD bond exists in basket validation when we can resolve CTD id.
        let resolved_ctd_id = self.resolve_ctd_bond_id()?;
        let ctd_exists = self
            .deliverable_basket
            .iter()
            .any(|bond| bond.bond_id == resolved_ctd_id);
        if !ctd_exists {
            return Err(finstack_quant_core::Error::Validation(format!(
                "resolved ctd_bond_id ({}) not found in deliverable_basket",
                resolved_ctd_id.as_str()
            )));
        }

        // If an embedded CTD bond is provided, it must match the CTD id and currency.
        if let Some(bond) = &self.ctd_bond {
            if bond.id != resolved_ctd_id {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "ctd_bond.id ({}) must match ctd_bond_id ({})",
                    bond.id.as_str(),
                    resolved_ctd_id.as_str()
                )));
            }
            if bond.notional.currency() != self.terms.currency {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "ctd_bond currency ({}) must match future currency ({})",
                    bond.notional.currency(),
                    self.terms.currency
                )));
            }
        }

        // Conversion factors validation
        for deliverable in &self.deliverable_basket {
            if !deliverable.conversion_factor.is_finite() || deliverable.conversion_factor <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "conversion_factor must be positive and finite for bond {}, got {}",
                    deliverable.bond_id.as_str(),
                    deliverable.conversion_factor
                )));
            }
        }

        if !self.terms.entry_price.is_finite() || self.terms.entry_price < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "terms.entry_price must be finite and non-negative, got {}",
                self.terms.entry_price
            )));
        }
        self.contract_specs.validate()?;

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
        if let Some(ctd_bond) = &self.ctd_bond {
            deps.merge(
                finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                    ctd_bond,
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
        let npv = self
            .terms
            .npv_from_model_price(self.id.as_str(), as_of, || {
                let (ctd_bond, conversion_factor) = self.embedded_ctd()?;
                super::pricer::BondFuturePricer::fair_price_for_future(
                    self,
                    ctd_bond,
                    conversion_factor,
                    market,
                    as_of,
                )
            })?;
        Money::from_model_value(npv, self.terms.currency)
    }

    fn applicable_metrics(
        &self,
        menu: &[finstack_quant_valuations_core::metrics::MetricId],
        registry: &finstack_quant_valuations_core::metrics::MetricRegistry,
    ) -> Vec<finstack_quant_valuations_core::metrics::MetricId> {
        use finstack_quant_valuations_core::metrics::MetricId;
        let mut metrics = registry.applicable_subset(menu, self.key());
        if self.ctd_bond.is_none()
            && self.terms.quoted_price.is_none()
            && self.terms.settlement_price.is_none()
        {
            metrics.retain(|metric| *metric != MetricId::Theta);
        }
        metrics
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.terms.settlement_date)
    }

    fn projected_fixing_observations(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        if self.terms.quoted_price.is_some() || self.terms.settlement_price.is_some() {
            return Ok(Vec::new());
        }
        let Some(ctd) = &self.ctd_bond else {
            return Ok(Vec::new());
        };
        ctd.projected_fixing_observations(market, as_of)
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
        if rolled_date >= self.delivery_start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondFuture theta horizon reaches physical delivery on {}; use the typed delivery result",
                self.delivery_start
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
            "BondFuture physical delivery cannot be represented as a standalone cashflow schedule; use the typed delivery result"
                .to_string(),
        ))
    }
}

#[cfg(test)]
#[path = "tests/types.rs"]
mod instrument_trait_tests;
