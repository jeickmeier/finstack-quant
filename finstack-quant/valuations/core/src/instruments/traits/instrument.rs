//! Instrument implementation used by the traits subsystem.
//!
use crate::instruments::MarketDependencies;
use crate::metrics::MetricId;
use crate::pricer::{Family, InstrumentType, ModelKey};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::{currency::Currency, dates::Date, money::Money, types::CurveId};
use std::any::Any;

use super::pricing_options::PricingOptions;

/// Borrow a concrete instrument as a trait object from an object-safe default method.
///
/// The blanket implementation performs the unsizing coercion where the
/// concrete type is known. Implementors of [`Instrument`] supply no extra code.
#[doc(hidden)]
pub trait AsInstrument {
    /// Return a borrowed view of this same instrument for registered pricing.
    fn as_instrument(&self) -> &dyn Instrument;
}

impl<T: Instrument> AsInstrument for T {
    fn as_instrument(&self) -> &dyn Instrument {
        self
    }
}

/// Product-authorized equivalent representation for evaluating a declared
/// subset of requested metrics in a separate fresh context without native seeds.
pub struct MetricsEquivalent {
    /// Transformed instrument representation owned by the product.
    pub instrument: Box<dyn Instrument>,
    /// Exact requested metric identifiers authorized to run on `instrument`.
    pub metrics: Vec<MetricId>,
}

/// Parts of the opening state an instrument keeps when it is priced at a later
/// date, see [`Instrument::horizon_observed_state`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HorizonHold {
    /// Observations dated inside the window (fixings, resets, exercise spots)
    /// take the level the opening market implies, even where the instrument
    /// records the observed one.
    pub observations: bool,
    /// Implied volatility stays at its opening quote.
    pub volatility: bool,
}

/// Contractual credit-index tranche selector for base-correlation lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditIndexTrancheContract {
    /// Published index series.
    pub series: u16,
    /// Published version within the series, starting at one.
    pub index_version: u16,
    /// Literal contractual maturity date.
    pub maturity: Date,
}

/// Contractual binding for an ordinary single-name credit default swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SingleNameCdsBinding<'a> {
    /// Credit/hazard curve identifier referenced by the protection leg.
    pub credit_curve_id: &'a CurveId,
    /// Currency of the protection notional.
    pub protection_currency: Currency,
    /// Scheduled end date of the premium leg (protection maturity).
    pub maturity: Date,
}

/// Unified instrument trait: identity, attributes, and pricing.
///
/// [`value`](Instrument::value) is the rounded NPV. [`value_raw`](Instrument::value_raw)
/// is the same economics before currency rounding (finite-difference risk).
/// [`price_with_metrics`](Instrument::price_with_metrics) is the canonical
/// NPV-plus-metrics entry point. Implement pricing in `base_value`; do not
/// override the public lifecycle wrappers.
///
/// # Method Index
///
/// - **Identity & downcasting:** `id`, `key`, `family`, `as_any`, `as_any_mut`,
///   `clone_box`, `attributes`, `attributes_mut`, `as_marginable`,
///   `credit_index_tranche_contract`, `single_name_cds_binding`.
/// - **Overrides & config:** `get_instrument_pricing_overrides{,_mut}`,
///   `get_metric_pricing_overrides{,_mut}`, `get_scenario_pricing_overrides{,_mut}`,
///   `default_model`, `scenario_spread_shock_supported`.
/// - **Validation & pricing:** `validate_invariants`, `validate_for_pricing`,
///   `resolve_pricing_as_of`, `base_value`, `valuation_details`, `value`,
///   `base_value_raw{,_with_currency}`, `value_raw{,_with_currency}`,
///   `price_with_metrics`, `composite_valuation`, `composite_primitives`.
/// - **Dependencies & risk hooks:** `market_dependencies{,_at}`, `fx_exposure`,
///   `repo_curve_id`, `seed_metric_context`, `metrics_equivalent`,
///   `metric_basis{,_in_market}`, `credit_spread_basis`, `applicable_metrics`,
///   `with_bumped_fx_quote`, `rate_risk_rebuild`.
/// - **Cashflows & lifecycle:** `includes_valuation_date_cashflows`,
///   `includes_cashflows_on`, `validate_cashflow_export`,
///   `cashflow_discount_curve`, `cashflow_export_terms`, `discounted_cashflow`,
///   `credit_cashflow_attribution`,
///   `earned_cash_interest`, `last_payment_date`, `expiry`, `notional_draw_date`,
///   `cash_entitlement_date`, `period_cash_override`, `period_cash_components`.
/// - **Horizon & observations:** `theta_observed_state`,
///   `horizon_observed_state`, `recorded_at`, `has_settlement_record`,
///   `projected_fixing_observations`.
///
/// # Examples
///
/// A minimal instrument: one payment of `notional` on `maturity`, valued
/// off its discount curve. Everything else on the trait has a default.
///
/// ```rust
/// use finstack_quant_cashflows::builder::CashFlowSchedule;
/// use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
/// use finstack_quant_cashflows::{CashflowScheduleSource,builder::{CashFlowMeta,CashflowRepresentation}};
/// use finstack_quant_core::dates::{Date, DayCount};
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_core::market_data::term_structures::DiscountCurve;
/// use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
/// use finstack_quant_valuations_core::instruments::pricing::discounting::schedule_pv;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{Attributes, CurveId};
/// use finstack_quant_core::{currency::Currency, Result};
/// use finstack_quant_valuations_core::instruments::{Instrument, MarketDependencies};
/// use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey};
/// use std::any::Any;
/// use time::macros::date;
///
/// #[derive(Clone)]
/// struct ZeroNote {
///     id: String,
///     notional: Money,
///     principal_change: Money,
///     maturity: Date,
///     curve: CurveId,
///     attributes: Attributes,
/// }
///
/// impl CashflowScheduleSource for ZeroNote {
///     fn raw_cashflow_schedule(&self, _: &MarketContext, _: Date) -> Result<CashFlowSchedule> {
///         let redemption = CashFlowParams::new(
///             self.maturity, None, self.notional, CFKind::Notional, 0.0, None,
///         ).with_principal(self.principal_change, self.maturity).build()?;
///         CashFlowSchedule::from_flows(
///             vec![redemption],
///             None, CashFlowMeta::new(CashflowRepresentation::Contractual),
///         )
///     }
/// }
///
/// impl Instrument for ZeroNote {
///     fn includes_valuation_date_cashflows(&self) -> bool { true }
///     fn id(&self) -> &str { &self.id }
///     fn key(&self) -> InstrumentType { InstrumentType::Bond }
///     fn default_model(&self) -> ModelKey { ModelKey::Discounting }
///     fn as_any(&self) -> &dyn Any { self }
///     fn as_any_mut(&mut self) -> &mut dyn Any { self }
///     fn attributes(&self) -> &Attributes { &self.attributes }
///     fn attributes_mut(&mut self) -> &mut Attributes { &mut self.attributes }
///     fn clone_box(&self) -> Box<dyn Instrument> { Box::new(self.clone()) }
///     fn expiry(&self) -> Option<Date> { Some(self.maturity) }
///     fn market_dependencies(&self) -> Result<MarketDependencies> {
///         let mut deps = MarketDependencies::new();
///         deps.curves.discount_curves.push(self.curve.clone());
///         Ok(deps)
///     }
///     fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
///         schedule_pv(self, market, as_of, &self.curve, self.includes_valuation_date_cashflows())
///     }
/// }
///
/// let note = ZeroNote {
///     id: "NOTE-1".into(),
///     notional: Money::from((1_000_000_i64, Currency::USD)),
///     principal_change: Money::from((-1_000_000_i64, Currency::USD)),
///     maturity: date!(2027-01-01),
///     curve: "USD-OIS".into(),
///     attributes: Attributes::default(),
/// };
/// let market = MarketContext::new().insert(
///     DiscountCurve::builder("USD-OIS")
///         .base_date(date!(2026-01-01))
///         .day_count(DayCount::Act365F)
///         .knots([(0.0, 1.0), (1.0, 0.95)])
///         .interp(InterpStyle::Linear)
///         .extrapolation(ExtrapolationPolicy::Extend)
///         .build()?,
/// )?;
/// let value = note.value(&market, date!(2026-01-01))?;
/// assert_eq!(value.currency(), Currency::USD);
/// assert!((value.amount() - 950_000.0).abs() < 1.0);
///
/// let boxed: Box<dyn Instrument> = Box::new(note);
/// assert_eq!(boxed.clone_box().id(), "NOTE-1");
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub trait Instrument: AsInstrument + CashflowProvider + Send + Sync {
    /// Get the instrument's unique identifier.
    ///
    /// Returns a stable string identifier that uniquely identifies this
    /// instrument within a portfolio or system. IDs should be immutable
    /// and consistent across serialization boundaries.
    ///
    /// # Returns
    ///
    /// String slice containing the instrument ID
    ///
    fn id(&self) -> &str;

    /// Get the strongly-typed instrument key for pricer dispatch.
    ///
    /// Returns the `InstrumentType` enum variant corresponding to this
    /// instrument's type. Used by the pricing registry to route instruments
    /// to the correct pricer implementation.
    ///
    /// # Returns
    ///
    /// `InstrumentType` enum variant (e.g., `InstrumentType::Bond`)
    ///
    fn key(&self) -> InstrumentType;

    /// The registration family whose pricers and metrics serve this
    /// instrument when the caller supplies no registry.
    ///
    /// Built-in instruments name the family that registers them
    /// (`impl_instrument_base!` supplies it), so pricing with
    /// [`PricingOptions::registry`] unset resolves that family's registries.
    /// The default is [`Family::unregistered`]: no pricers and only the
    /// universal metrics. An instrument defined outside the built-in families
    /// is priced through its own [`Instrument::value`] or through a registry
    /// passed in the pricing options.
    fn family(&self) -> &'static Family {
        Family::unregistered()
    }

    /// Access to the concrete type for downcasting.
    ///
    /// Enables downcasting from `dyn Instrument` trait objects to concrete
    /// instrument types using `Any::downcast_ref()`.
    ///
    /// # Returns
    ///
    /// Reference to `dyn Any` for dynamic type checking
    ///
    fn as_any(&self) -> &dyn Any;

    /// Access to the concrete type for mutable downcasting.
    ///
    /// Enables mutable downcasting from `dyn Instrument` trait objects to
    /// concrete instrument types using `Any::downcast_mut()`. Used by
    /// scenario adapters that need to modify typed instrument state
    /// (e.g., correlation shocks on `StructuredCredit`).
    fn as_any_mut(&mut self) -> &mut dyn Any;

    /// Pre-seed a metric context with instrument-specific cached data.
    ///
    /// This hook allows instruments to supply pre-computed values (e.g., cashflows,
    /// discount curve ID, notional) into a [`MetricContext`](crate::metrics::MetricContext)
    /// before the metrics pipeline runs, avoiding redundant computation.
    ///
    /// The default implementation is a no-op. Instruments with expensive cashflow
    /// generation (e.g., structured credit waterfall simulation) should override
    /// this to pre-seed the context.
    ///
    /// # Arguments
    ///
    /// * `context` - Mutable metric context to seed
    /// * `market` - Market data context (for computing cashflows if needed)
    /// * `as_of` - Valuation date
    fn seed_metric_context(
        &self,
        _context: &mut crate::metrics::MetricContext,
        _market: &MarketContext,
        _as_of: Date,
    ) {
        // Default no-op
    }

    /// Expose this instrument as a [`finstack_quant_margin::Marginable`] when supported.
    ///
    /// This hook enables the portfolio margin aggregator to obtain margin
    /// sensitivities without relying on manual downcasting for each concrete
    /// instrument type.
    ///
    /// Instruments that implement [`finstack_quant_margin::Marginable`] should override
    /// this method to return `Some(self)`. The default implementation returns
    /// `None`, indicating that the instrument does not support margin calculations.
    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        None
    }

    /// Get immutable reference to instrument attributes.
    ///
    /// Returns attributes containing tags and metadata for categorization
    /// and scenario selection.
    ///
    /// # Returns
    ///
    /// Reference to `Attributes`
    fn attributes(&self) -> &Attributes;

    /// Get mutable reference to instrument attributes.
    ///
    /// Allows modifying tags and metadata after instrument construction.
    ///
    /// # Returns
    ///
    /// Mutable reference to `Attributes`
    fn attributes_mut(&mut self) -> &mut Attributes;

    /// Get instrument-owned pricing inputs.
    fn get_instrument_pricing_overrides(
        &self,
    ) -> Option<&crate::instruments::pricing_overrides::InstrumentPricingOverrides> {
        None
    }

    /// Get mutable instrument-owned pricing inputs.
    fn get_instrument_pricing_overrides_mut(
        &mut self,
    ) -> Option<&mut crate::instruments::pricing_overrides::InstrumentPricingOverrides> {
        None
    }

    /// Get metric-only pricing controls.
    fn get_metric_pricing_overrides(
        &self,
    ) -> Option<&crate::instruments::pricing_overrides::MetricPricingOverrides> {
        None
    }

    /// Get mutable metric-only pricing controls.
    fn get_metric_pricing_overrides_mut(
        &mut self,
    ) -> Option<&mut crate::instruments::pricing_overrides::MetricPricingOverrides> {
        None
    }

    /// Get scenario-only pricing adjustments.
    fn get_scenario_pricing_overrides(
        &self,
    ) -> Option<&crate::instruments::pricing_overrides::ScenarioPricingOverrides> {
        None
    }

    /// Get mutable scenario-only pricing adjustments.
    fn get_scenario_pricing_overrides_mut(
        &mut self,
    ) -> Option<&mut crate::instruments::pricing_overrides::ScenarioPricingOverrides> {
        None
    }

    /// Whether this instrument's pricer consumes
    /// [`ScenarioPricingOverrides::scenario_spread_shock_bp`](crate::instruments::pricing_overrides::ScenarioPricingOverrides::scenario_spread_shock_bp)
    /// in its current configuration.
    ///
    /// Scenario engines use this to route instrument-level spread shocks: when
    /// `true`, the shock is accumulated into the scenario overrides and applied
    /// as an additional flat Z-spread during valuation; when `false`, callers
    /// must fall back to other mechanisms (e.g. metadata tagging or curve-level
    /// shocks) because setting the override would either be ignored or rejected
    /// at pricing time.
    ///
    /// The default implementation returns `false`. Implementations should
    /// return `true` only when the shock is consumed exactly (no silent
    /// no-ops): e.g. `Bond` returns `true` for bonds without embedded options,
    /// without an assigned credit curve, and without a price-pinning quote
    /// override other than `quoted_z_spread`.
    fn scenario_spread_shock_supported(&self) -> bool {
        false
    }

    /// Clone this instrument as a boxed trait object.
    ///
    /// Enables cloning instruments behind trait objects. Required because
    /// `Clone` cannot be made into a trait object directly.
    ///
    /// # Returns
    ///
    /// Boxed clone of the instrument
    ///
    fn clone_box(&self) -> Box<dyn Instrument>;

    /// Returns a normalized instrument for computing spread/yield metrics.
    ///
    /// When a non-discounting model (hazard, MC, OAS) produces a price, the
    /// standard metrics pipeline solves z-spread, YTM, duration, etc. against
    /// the instrument's cashflows.  For instruments with non-standard cashflow
    /// structures (e.g. PIK bonds with compounded terminal notional), the
    /// "native" z-spread is not comparable to a standard cash-pay bond.
    ///
    /// Return a product-authorized equivalent representation for a declared
    /// subset of the requested metrics under `model`.
    ///
    /// Generic enrichment does not infer equivalent execution from the model
    /// key or metric names alone. Return `Some` only when this product
    /// explicitly authorizes evaluating `metrics` on the returned instrument
    /// in its own fresh context without native pricer seeds.
    ///
    /// # Arguments
    ///
    /// * `_model` - Selected pricing model producing the base valuation.
    /// * `_metrics` - Requested metric identifiers for this valuation.
    fn metrics_equivalent(
        &self,
        _model: ModelKey,
        _metrics: &[MetricId],
    ) -> Option<MetricsEquivalent> {
        None
    }

    /// Resolve the registered basis under this product's structural conventions.
    ///
    /// # Arguments
    ///
    /// * `registry` - Active metric registry whose declarations govern sizing and aggregation.
    /// * `id` - Full metric key, preserving factor and tenor coordinates.
    fn metric_basis(
        &self,
        registry: &crate::metrics::MetricRegistry,
        id: &MetricId,
    ) -> Option<crate::metrics::MetricBasis> {
        let mut basis = registry.declared_basis(id, self.key())?;
        if basis.shock == crate::metrics::ShockBasis::ParSpread {
            basis.shock = self.credit_spread_basis(id);
        }
        Some(basis)
    }

    /// Spread being moved by a registered parallel or bucketed CS01 owner.
    ///
    /// # Arguments
    ///
    /// * `_id` - Emitted key, including any issuer and tenor coordinates.
    ///   A product may use a different spread for a parallel and a key-rate shock.
    fn credit_spread_basis(&self, _id: &MetricId) -> crate::metrics::ShockBasis {
        crate::metrics::ShockBasis::ParSpread
    }

    /// Resolve a priced basis when child instruments depend on market state.
    ///
    /// # Arguments
    ///
    /// * `registry` - Active metric registry used by the reporting calculation.
    /// * `id` - Emitted metric key, preserving factor and tenor coordinates.
    /// * `_market` - Original pricing market used to resolve child shock conventions.
    fn metric_basis_in_market(
        &self,
        registry: &crate::metrics::MetricRegistry,
        id: &MetricId,
        _market: &MarketContext,
    ) -> Option<crate::metrics::MetricBasis> {
        self.metric_basis(registry, id)
    }

    /// Narrow a metric menu to the entries this instrument can compute.
    ///
    /// Pricing is strict: it rejects a requested metric the instrument cannot
    /// produce. Engines that offer one fixed menu to heterogeneous instruments
    /// (portfolio valuation, composite legs) narrow it here first. The default
    /// keeps the entries `registry` has a calculator for on this instrument's
    /// [`key`](Self::key). Instruments whose metrics do not come from their own
    /// registry entry override it; a composite reports the additive entries
    /// that at least one of its legs supports.
    ///
    /// # Arguments
    ///
    /// * `menu` - Candidate metric identifiers, in caller order; the returned
    ///   subset keeps that order and any duplicates.
    /// * `registry` - Metric registry whose calculators decide applicability;
    ///   pass the pricing options' registry, or the standard registry when
    ///   none is configured.
    ///
    /// # Returns
    ///
    /// The menu entries this instrument can compute. An empty result means it
    /// can compute none of them.
    fn applicable_metrics(
        &self,
        menu: &[MetricId],
        registry: &crate::metrics::MetricRegistry,
    ) -> Vec<MetricId> {
        registry.applicable_subset(menu, self.key())
    }

    /// Validate instrument-specific structural and economic invariants.
    ///
    /// The default implementation accepts the instrument. Types with domain
    /// invariants that Serde cannot express (for example positive strikes,
    /// distinct basis indices, or aligned reset schedules) override this
    /// method. JSON, Python, WASM, and direct Rust pricing all call the same
    /// hook through [`Instrument::validate_for_pricing`].
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        Ok(())
    }

    /// Validate the complete instrument boundary before pricing or exposing a
    /// deserialized payload to a host language.
    fn validate_for_pricing(&self) -> finstack_quant_core::Result<()> {
        self.validate_invariants()?;
        if let Some(overrides) = self.get_instrument_pricing_overrides() {
            overrides.validate()?;
        }
        if let Some(overrides) = self.get_metric_pricing_overrides() {
            overrides.validate()?;
        }
        if let Some(overrides) = self.get_scenario_pricing_overrides() {
            overrides.validate()?;
        }
        Ok(())
    }

    /// Compute the unshocked present-value kernel used by canonical wrappers.
    ///
    /// This low-level extension hook assumes validation and effective-date
    /// resolution have already completed. Implementations must not apply
    /// scenario overrides. Public callers should use [`Instrument::value`],
    /// [`Instrument::value_raw`], or [`Instrument::price_with_metrics`].
    ///
    /// The returned [`Money`] is the model's rounded base result before scenario
    /// application. Callers that need pre-rounding arithmetic should implement
    /// or use the corresponding raw kernel through [`Instrument::value_raw`].
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context containing discount curves, forward curves,
    ///   volatility surfaces, and other pricing inputs
    /// * `as_of` - Valuation date (T+0)
    ///
    /// # Returns
    ///
    /// Present value in the instrument's native currency
    ///
    /// # Errors
    ///
    /// Returns error if required market data is missing or the model calculation
    /// fails. Implementations may defensively validate, but canonical validation
    /// belongs to the public wrapper lifecycle.
    ///
    /// # Override contract
    ///
    /// - Market quotes and model configuration are consumed here when relevant.
    /// - Scenario overrides are applied only by the canonical wrapper lifecycle.
    /// - Metric overrides are consumed only by the metrics pipeline.
    fn base_value(&self, market: &MarketContext, as_of: Date)
    -> finstack_quant_core::Result<Money>;

    /// Resolve the effective valuation date used to price and stamp this instrument.
    ///
    /// Most instruments price and stamp their result with the `as_of` requested
    /// by the caller. The default implementation therefore returns `Ok(requested)`
    /// unchanged.
    ///
    /// A small number of instruments derive their own valuation date from their
    /// own state or market data and intentionally ignore the requested `as_of`
    /// (e.g. a dated DCF anchors valuation to its authored `valuation_date`).
    /// Such instruments override this method and [`Instrument::pricing_as_of_rule`];
    /// the canonical direct and registry wrappers then use the returned date for
    /// both [`Instrument::base_value`] and result stamps.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context (may be consulted to derive the date)
    /// * `requested` - The valuation date requested by the caller
    ///
    /// # Returns
    ///
    /// The checked effective valuation date to use for pricing and stamping.
    ///
    /// # Errors
    ///
    /// Returns a validation or market-data error when the product's effective
    /// valuation date cannot be resolved.
    fn resolve_pricing_as_of(
        &self,
        _market: &MarketContext,
        requested: Date,
    ) -> finstack_quant_core::Result<Date> {
        Ok(requested)
    }

    /// Stable name of the rule used by [`Instrument::resolve_pricing_as_of`] to
    /// choose the effective valuation date.
    ///
    /// Defaults to `"requested_as_of"`. Products that override
    /// [`Instrument::resolve_pricing_as_of`] should also override this method so
    /// [`ValuationProvenance`](crate::results::ValuationProvenance) records both
    /// the effective date and the rule that produced it.
    fn pricing_as_of_rule(&self) -> &'static str {
        "requested_as_of"
    }

    /// Optional typed [`ValuationDetails`](crate::results::ValuationDetails)
    /// to attach to this instrument's [`ValuationResult`](crate::results::ValuationResult).
    ///
    /// The generic instrument pricer
    /// ([`GenericInstrumentPricer`](crate::instruments::pricing::GenericInstrumentPricer))
    /// calls this after computing PV and, when `Some`, attaches the returned
    /// details via [`ValuationResult::with_details`](crate::results::ValuationResult::with_details).
    /// FX-bearing instruments (`FxForward`, `FxOption`, `QuantoOption`) use
    /// this to surface the FX matrix triangulation flag — satisfying the
    /// project-wide FX-policy-visibility invariant — without requiring a
    /// per-instrument bespoke pricer.
    ///
    /// Default implementation returns `None`.
    fn valuation_details(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> Option<crate::results::ValuationDetails> {
        None
    }

    /// Compute the scenario-adjusted present value.
    ///
    /// Default implementation invokes [`Instrument::base_value`] and applies any
    /// active [`crate::instruments::pricing_overrides::ScenarioPricingOverrides`] exactly once. Instruments should not
    /// override this method; implement pricing logic in `base_value` instead.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context
    /// * `as_of` - Valuation date used as the discounting anchor
    ///
    /// # Returns
    ///
    /// Dirty NPV of remaining cashflows discounted to `as_of` (not a quoted
    /// dirty price at the instrument's settlement date). Bond quote metrics
    /// such as YTM, z-spread, and discount margin stay settlement-anchored.
    fn value(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<Money> {
        let lifecycle = crate::instruments::lifecycle::ValidatedPricingLifecycle::new(self)?;
        let effective_as_of = lifecycle.effective_as_of(market, as_of)?;
        let base = self.base_value(market, effective_as_of)?;
        lifecycle.apply_value(base)
    }

    /// Compute the base present value as raw f64, before scenario adjustments.
    ///
    /// This is an unchecked, unshocked pre-Money pricing kernel. The default
    /// delegates to [`Instrument::base_value_raw_with_currency`] and discards
    /// the currency; it never falls back to a rounded `Money::amount()`.
    /// Public callers must enter through [`Instrument::value_raw`], which owns
    /// validation, effective-date resolution, and scenario application.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context used by the instrument pricing kernel.
    /// * `as_of` - Effective valuation date after lifecycle date resolution.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the instrument does not implement an
    /// unrounded raw pricing kernel, or propagates market/pricing errors.
    fn base_value_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.base_value_raw_with_currency(market, as_of)
            .map(|(value, _)| value)
    }

    /// Compute the raw base present value and its reporting currency together.
    ///
    /// One unrounded pricing call yields both values before currency rounding.
    /// Instruments with a raw pre-Money kernel implement this method so risk
    /// calculations and composite leg aggregation obtain full-precision `f64`
    /// PVs rather than rounded `Money::amount()` values. Money-only instruments
    /// inherit the default error so finalized `Money` values are never mistaken
    /// for raw prices.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context used by the instrument pricing kernel.
    /// * `as_of` - Valuation date after public lifecycle date resolution.
    ///
    /// # Returns
    ///
    /// Unrounded raw present value and the currency in which that value is
    /// denominated.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when this instrument
    /// has no raw pre-Money pricing kernel, or propagates market/pricing errors.
    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        Err(finstack_quant_core::Error::Validation(format!(
            "instrument '{}' ({}) does not implement an unrounded raw valuation kernel",
            self.id(),
            self.key()
        )))
    }

    /// Compute the present value as raw f64 (high precision path for risk calculations).
    ///
    /// This method returns the NPV as an unrounded f64, avoiding the precision loss
    /// that occurs when Money rounds to currency decimal places (e.g., 2 for USD).
    /// This is critical for finite difference sensitivity calculations where small
    /// PV differences matter (e.g., bucketed DV01, key-rate sensitivities).
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context containing discount curves, forward curves, etc.
    /// * `as_of` - Valuation date (T+0)
    ///
    /// # Returns
    ///
    /// Present value as raw f64 without currency rounding
    ///
    /// # Default Implementation
    ///
    /// The default implementation validates, resolves the effective valuation
    /// date, invokes [`Instrument::base_value_raw`], and applies the scenario
    /// price shock once without routing the value through `Money`. Instruments
    /// must not override this lifecycle wrapper; high-precision implementations
    /// belong in [`Instrument::base_value_raw_with_currency`] and
    /// [`Instrument::base_value_raw`].
    ///
    /// `value_raw()` should represent the same economics as [`Instrument::value`]
    /// before currency rounding, not a different pricing convention.
    fn value_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        let lifecycle = crate::instruments::lifecycle::ValidatedPricingLifecycle::new(self)?;
        let effective_as_of = lifecycle.effective_as_of(market, as_of)?;
        let base = self.base_value_raw(market, effective_as_of)?;
        lifecycle.apply_raw_value(base)
    }

    /// Compute the raw present value together with its reporting currency.
    ///
    /// This is the currency-aware counterpart to [`Instrument::value_raw`].
    /// It executes one validated raw pricing kernel, resolves the effective
    /// valuation date, and applies any scenario price adjustment exactly once.
    /// Risk engines use it when they need high-precision finite differences and
    /// must also reject accidental cross-currency aggregation.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context containing the pricing inputs.
    /// * `as_of` - Requested valuation date.
    ///
    /// # Returns
    ///
    /// Scenario-adjusted raw present value and its reporting currency.
    ///
    /// # Errors
    ///
    /// Returns instrument-validation, market-data, effective-date, or pricing
    /// errors from the same lifecycle used by [`Instrument::value_raw`].
    fn value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        let lifecycle = crate::instruments::lifecycle::ValidatedPricingLifecycle::new(self)?;
        let effective_as_of = lifecycle.effective_as_of(market, as_of)?;
        let (base, currency) = self.base_value_raw_with_currency(market, effective_as_of)?;
        Ok((lifecycle.apply_raw_value(base)?, currency))
    }

    /// Return the product-owned default pricing model for this instrument.
    ///
    /// Every instrument explicitly declares its canonical model selection from
    /// admitted contract terms (no blanket `ModelKey::Discounting` default).
    fn default_model(&self) -> ModelKey;

    /// Compute present value with specified risk metrics.
    ///
    /// This method computes NPV plus any requested risk metrics (duration, DV01,
    /// Greeks, etc.). Metrics are computed on-demand based on the provided list,
    /// enabling efficient calculation of only the required sensitivities.
    ///
    /// This is the canonical pricing entry point for most callers. By default,
    /// it prices with [`Instrument::default_model`]. To force a different
    /// registered pricing path, pass [`PricingOptions::with_model`].
    ///
    /// PV is always returned in [`crate::results::ValuationResult::value`].
    /// Requested metrics are stored in `ValuationResult::get_measures` and must be
    /// interpreted using their [`crate::metrics::MetricId`] contracts. With
    /// [`PricingOptions::retain_base_on_metric_failure`], a failed enrichment
    /// batch publishes only the model's measures and records the failure in
    /// [`crate::results::ValuationResult::metric_failure`].
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context containing all pricing inputs
    /// * `as_of` - Valuation date (T+0)
    /// * `metrics` - List of metric IDs to compute (e.g., `MetricId::Dv01`)
    /// * `options` - Optional overrides for config, market history, registry,
    ///   or explicit model selection
    ///
    /// # Returns
    ///
    /// `ValuationResult` containing:
    /// - Present value
    /// - Computed risk metrics
    /// - Calculation metadata (timing, precision, etc.)
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - Required market data is missing
    /// - Metric calculation fails under the default strict policy
    /// - Instrument configuration is invalid
    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
        options: PricingOptions,
    ) -> std::result::Result<crate::results::ValuationResult, crate::pricer::PricingError> {
        let mut options = options;
        let model = options.model.take().unwrap_or_else(|| self.default_model());
        let registry = options
            .registry
            .take()
            .unwrap_or_else(|| self.family().shared_pricers());
        registry.price_with_metrics_arc(
            self.as_instrument(),
            model,
            market,
            as_of,
            metrics,
            options,
        )
    }

    /// Unified market data dependencies for this instrument.
    ///
    /// This is the canonical dependency surface: every instrument declares its
    /// market data needs, so an empty set means the instrument genuinely reads
    /// no market data (see the `no_market_dependencies` coverage-manifest flag).
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies>;

    /// Resolve market dependencies that depend on the live valuation state.
    ///
    /// # Arguments
    ///
    /// * `market` - Frozen market supplying instrument inputs at valuation.
    /// * `as_of` - Date at which the product's live value and currencies apply.
    fn market_dependencies_at(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<MarketDependencies> {
        let _ = (market, as_of);
        self.market_dependencies()
    }

    /// FX exposure for this instrument.
    ///
    /// Returns the currency pair if this instrument has FX exposure.
    /// Used by FX attribution to measure spot rate changes.
    ///
    /// Default implementation returns `None`.
    ///
    /// # Returns
    ///
    /// `Some((base, quote))` if FX-sensitive, `None` otherwise
    ///
    /// # Examples
    ///
    /// FX Forward would return `Some((USD, EUR))` for a USD/EUR forward.
    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        None
    }

    /// Repo (financing) discount curve ID for this instrument.
    ///
    /// Returns the funding or repo curve used to finance the position for
    /// carry cost calculations.
    ///
    /// Default implementation returns `None`.
    fn repo_curve_id(&self) -> Option<CurveId> {
        None
    }

    /// Whether valuation includes cash payable on the valuation date.
    ///
    /// Return `true` when a scheduled payment dated on the valuation date
    /// remains in holder PV. Return `false` when that payment is settled.
    /// This is the default used by [`Self::includes_cashflows_on`] for each date.
    fn includes_valuation_date_cashflows(&self) -> bool;

    /// Whether cash due on this valuation date is still included in holder PV.
    ///
    /// Row valuation and period returns share this boundary. By default the
    /// instrument uses its same-day convention on every date.
    ///
    /// # Arguments
    ///
    /// * `_as_of` - Valuation date on which the scheduled cash is payable.
    ///
    /// # Errors
    ///
    /// Returns an error if the product cannot resolve its settlement calendar.
    fn includes_cashflows_on(&self, _as_of: Date) -> finstack_quant_core::Result<bool> {
        Ok(self.includes_valuation_date_cashflows())
    }

    /// Copy of this instrument whose observation state covers a theta roll.
    ///
    /// Theta holds the market fixed: spot stays at its `as_of` level over
    /// `[as_of, rolled_date]`. A path-dependent instrument whose monitoring or
    /// observation window the roll enters therefore observes the current spot
    /// throughout it. A barrier or touch is breached over the roll only if it
    /// is already breached or the current spot is at or beyond the barrier.
    /// The theta calculator reprices the returned copy at `rolled_date` and
    /// keeps `self` for the `as_of` valuation and the period cash.
    ///
    /// The default returns `None` (the instrument carries no observation
    /// state that the roll changes). Only instrument-held state is rolled.
    /// Market-held fixings, such as `FIXING:*` rate series or historical price
    /// series, are not added to the rolled market.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of`; supplies the spot that is held fixed
    ///   over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at, after capping at expiry;
    ///   later than `as_of`.
    /// * `model` - Pricing model used for the roll, identifying any opening market quotes to hold fixed.
    ///
    /// # Returns
    ///
    /// `Some(copy)` with the observations or model inputs held over the horizon,
    /// else `None` to reprice `self` unchanged.
    ///
    /// # Errors
    ///
    /// Returns an error when a required spot or opening volatility quote cannot
    /// be resolved from `market`.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: ModelKey,
    ) -> finstack_quant_core::Result<Option<Box<dyn Instrument>>> {
        let _ = (market, as_of, rolled_date, model);
        Ok(None)
    }

    /// Opening state the instrument keeps when it is priced at `rolled_date`
    /// on a horizon or attribution market.
    ///
    /// Attribution reprices one market family at a time, so it holds only the
    /// opening state that belongs to the family still at its opening level:
    /// the opening spot is observed only while spot itself is held, and the
    /// opening volatility only while volatility is held.
    ///
    /// The default suits an instrument whose [`Self::theta_observed_state`]
    /// holds observations alone. An instrument that also freezes opening
    /// volatility there overrides this method and applies each flag to its own
    /// part.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of`; supplies opening spot, quotes and levels
    ///   held over the roll.
    /// * `as_of` - Opening valuation date the roll starts from.
    /// * `rolled_date` - Target horizon date, later than `as_of`.
    /// * `model` - Pricing model used for the roll.
    /// * `hold` - Which parts of the opening state to keep.
    ///
    /// # Returns
    ///
    /// `Some(copy)` with the held state, or `None` to reprice `self`
    /// unchanged, with the observations it records.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::theta_observed_state`].
    fn horizon_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: ModelKey,
        hold: HorizonHold,
    ) -> finstack_quant_core::Result<Option<Box<dyn Instrument>>> {
        if !hold.observations {
            return Ok(None);
        }
        self.theta_observed_state(market, as_of, rolled_date, model)
    }

    /// The same contract with its record of events stated at `as_of`.
    ///
    /// Some contracts carry a dated record: which observations were published,
    /// or whether the claim was discharged. One record cannot value both ends
    /// of a period, so total return and attribution restate it at each end.
    /// The levels themselves still come from the market of that date.
    ///
    /// # Arguments
    /// * `as_of` - Valuation date the record is stated at.
    ///
    /// # Returns
    ///
    /// `Some(copy)` with the restated record, or `None` when the contract
    /// carries no dated record or it is already stated at `as_of`.
    fn recorded_at(&self, as_of: Date) -> Option<Box<dyn Instrument>> {
        let _ = as_of;
        None
    }

    /// Whether the instrument records the observation that fixes the cash paid
    /// on its last payment date.
    ///
    /// Total return over a window that crosses the settlement needs that cash.
    /// When this is `true`, valuing the instrument on the payment date gives
    /// the cash from the instrument's own record (an exercise spot, an expiry
    /// fixing, a final settlement price) and needs no market observation. When
    /// it is `false` the settled amount is unknown, and collecting the realized
    /// cash of such a window fails instead of reporting zero.
    fn has_settlement_record(&self) -> bool {
        false
    }

    /// Whether this contract can only settle at its last payment, with no
    /// intervening coupons or contractual rate resets. A payoff record can
    /// still be required to determine the terminal amount.
    fn has_only_terminal_payment(&self) -> bool {
        matches!(
            self.key(),
            InstrumentType::AsianOption
                | InstrumentType::BarrierOption
                | InstrumentType::BermudanSwaption
                | InstrumentType::CdsOption
                | InstrumentType::CliquetOption
                | InstrumentType::CommodityAsianOption
                | InstrumentType::CommoditySpotOption
                | InstrumentType::CommoditySpreadOption
                | InstrumentType::CommoditySwaption
                | InstrumentType::EquityOption
                | InstrumentType::FxBarrierOption
                | InstrumentType::FxDigitalOption
                | InstrumentType::FxOption
                | InstrumentType::FxTouchOption
                | InstrumentType::LookbackOption
                | InstrumentType::QuantoOption
                | InstrumentType::Swaption
        )
    }

    /// Raw projected benchmark fixings needed to hold crossed resets across a
    /// forward valuation roll starting at `as_of`.
    ///
    /// Products with only terminal settlement or a separate path-observation
    /// process have no contractual benchmark resets. Otherwise this collects
    /// [`Self::period_cash_components`] observations when present, or reads
    /// `projected_fixings` from [`CashflowProvider::cashflow_schedule`](finstack_quant_cashflows::CashflowProvider::cashflow_schedule). Scheduleless instruments whose valuation
    /// depends on an underlying fixing schedule (or carries no fixings)
    /// override this method so theta, attribution and scenario rolls share one
    /// contract.
    ///
    /// # Arguments
    /// * `market` - Opening market at `as_of` used to project coupon schedules.
    /// * `as_of` - Opening valuation date for schedule generation and resets.
    /// * `horizon` - Closing valuation date. A source may return all its opening
    ///   projections or only those needed by this date. The roll selects releases.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying schedule cannot be built.
    fn projected_fixing_observations(
        &self,
        market: &MarketContext,
        as_of: Date,
        horizon: Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        // These paths track spot, barrier, range and inflation observations
        // through their own information state, independently of coupon resets.
        if self.has_only_terminal_payment()
            || matches!(
                self.key(),
                InstrumentType::Autocallable
                    | InstrumentType::Tarn
                    | InstrumentType::Snowball
                    | InstrumentType::RangeAccrual
                    | InstrumentType::CallableRangeAccrual
                    | InstrumentType::InflationCapFloor
            )
        {
            return Ok(Vec::new());
        }
        let components = self.period_cash_components();
        if !components.is_empty() {
            let mut observations = Vec::new();
            for (leg, _) in components {
                observations.extend(leg.projected_fixing_observations(market, as_of, horizon)?);
            }
            return Ok(observations);
        }
        let schedule = self.cashflow_schedule(market, as_of)?;
        Ok(schedule.get_meta().projected_fixings.clone())
    }

    /// Optional contractual period-cash override for scheduleless instruments.
    ///
    /// Physically settled forwards such as bond futures and agency TBAs cannot
    /// expose a standalone cashflow schedule, yet have zero interim contractual
    /// cash while the horizon ends strictly before physical delivery or
    /// settlement. Coupon options (caps, CMS options, range accruals) pay
    /// before their last payment date and list no schedule, so they return the
    /// coupons settled in the window here. A single terminal payment needs no
    /// override: period cash values it on [`Self::last_payment_date`].
    /// Returning `Ok(None)` falls back to
    /// [`Self::period_cash_components`] and [`CashflowProvider::cashflow_schedule`](finstack_quant_cashflows::CashflowProvider::cashflow_schedule).
    ///
    /// # Arguments
    ///
    /// * `curves` - Opening market snapshot used if cash conversion or schedule lookup is required.
    /// * `start_date` - Opening valuation date of the period-cash window.
    /// * `end_date` - Closing valuation date of the period-cash window.
    /// * `base_currency` - Reporting currency for the returned [`crate::metrics::PeriodCash`].
    ///
    /// # Errors
    ///
    /// Returns an error if the instrument cannot determine its delivery or settlement boundary.
    fn period_cash_override(
        &self,
        curves: &MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<crate::metrics::PeriodCash>> {
        let _ = (curves, start_date, end_date, base_currency);
        Ok(None)
    }

    /// Last date with outstanding settlement economics for period-carry metrics.
    ///
    /// Defaults to contractual expiry. Products with adjusted or lagged cash
    /// settlement override this independently of option exercise expiry.
    ///
    /// # Arguments
    /// * `curves` - Market inputs used by products that construct projected cashflows.
    /// * `as_of` - Valuation date used to resolve historical versus projected receipts.
    fn last_payment_date(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        let _ = (curves, as_of);
        Ok(self.expiry())
    }

    /// Get the instrument's expiry or maturity date, if applicable.
    ///
    /// Returns the date at which the instrument expires, matures, or otherwise
    /// terminates. Payment-based metrics also inspect the cashflow schedule:
    /// adjusted or lagged settlement can occur after this contractual date.
    ///
    /// # Returns
    ///
    /// - `Some(Date)` for instruments with a defined expiry/maturity
    /// - `None` for instruments without a clear expiry (e.g., equity spot positions)
    ///
    fn expiry(&self) -> Option<Date> {
        None
    }

    /// Date of an opening notional draw that the cashflow schedule carries
    /// but the PV leaves out.
    ///
    /// Period cash (theta, carry, horizon P&L) counts every economic flow
    /// that leaves PV inside the window. A negative notional flow on this
    /// date is skipped instead, because it never entered PV: a fixed bond's
    /// schedule opens with the purchase price on its issue date, while its PV
    /// values coupons and redemption only. Override only when both hold.
    /// An instrument whose PV includes the draw before it settles (a
    /// forward-start deposit, a convertible priced before issue) keeps the
    /// default `None`, so the draw counts as cash once it is paid.
    fn notional_draw_date(&self) -> Option<Date> {
        None
    }

    /// Date on which the holder's claim to `flow` leaves PV.
    ///
    /// Period cash (theta, carry, horizon P&L) counts a flow in the window
    /// that contains this date, so the cash enters the window in which PV
    /// drops it. The default is the payment date. An instrument whose PV
    /// drops a flow before it is paid overrides this: a bond with an
    /// ex-coupon rule drops the coupon on its ex-date, and the holder on that
    /// date keeps the coupon as a receivable. FX conversion of the flow still
    /// uses its payment date.
    ///
    /// # Arguments
    ///
    /// * `flow` - Scheduled cashflow from [`CashflowProvider::cashflow_schedule`].
    ///
    /// # Errors
    ///
    /// Returns an error when the entitlement date cannot be resolved, for
    /// example an ex-date on an unknown calendar.
    fn cash_entitlement_date(
        &self,
        flow: &finstack_quant_core::cashflow::CashFlow,
    ) -> finstack_quant_core::Result<Date> {
        Ok(flow.get_date())
    }

    /// Signed component holdings whose marks define cash earned over a roll.
    ///
    /// Return an empty list to use the instrument's own schedule. When a
    /// position combines independently valued assets and liabilities, each
    /// component supplies its own cash entitlement and settlement boundaries.
    /// Each signed multiplier scales one component's scheduled amounts, for
    /// example +1 for a property and -1 for its lender's claim. Supply the
    /// underlying instruments directly and exclude investment outlays used
    /// only in prospective return calculations.
    fn period_cash_components(&self) -> Vec<(&dyn Instrument, f64)> {
        Vec::new()
    }

    /// Copy of the instrument with its own quoted FX level moved by
    /// `relative`.
    ///
    /// FX instruments that carry a spot or forward quote price off that quote
    /// rather than the market FX matrix, so the FX01 calculator bumps the
    /// quote. `Some(copy)` holds every quoted level scaled by `1 + relative`
    /// in the instrument's quoting direction; `None` means the instrument
    /// prices off the market alone and the calculator bumps the market FX
    /// pairs instead. The default is `None`.
    ///
    /// # Arguments
    ///
    /// * `relative` - Signed relative move of the quoted level as a decimal
    ///   (`0.01` for +1%).
    /// * `as_of` - Valuation date of the reprice. A fixing recorded on the
    ///   contract replaces the quote only from its own date.
    fn with_bumped_fx_quote(&self, relative: f64, as_of: Date) -> Option<Box<dyn Instrument>> {
        let _ = (relative, as_of);
        None
    }

    /// Price the unshocked composite headline, mandatory leg details and actual dependencies.
    /// Atomic instruments delegate to their registered model by returning `None`.
    ///
    /// # Arguments
    ///
    /// * `pricing` - Scoped access to a single market, date and child registry.
    /// * `metrics` - Parent menu in request order. An empty menu still requires leg details.
    fn composite_valuation(
        &self,
        pricing: &mut crate::pricer::CompositePricing<'_>,
        metrics: &[MetricId],
    ) -> finstack_quant_core::Result<Option<(crate::results::ValuationResult, MarketDependencies)>>
    {
        let _ = (pricing, metrics);
        Ok(None)
    }

    /// Return the flattened primitive exposures and reporting currency for a
    /// composite instrument.
    ///
    /// Atomic instruments return `Ok(None)`.
    ///
    /// # Errors
    ///
    /// Propagates composite flattening errors.
    fn composite_primitives(
        &self,
    ) -> finstack_quant_core::Result<
        Option<(Currency, Vec<crate::results::composite::PrimitiveExposure>)>,
    > {
        Ok(None)
    }

    /// Return the explicit credit-index tranche selector for base-correlation
    /// lookup when this instrument is a `CdsTranche` using an explicit copula.
    ///
    /// All other instruments return `None`.
    fn credit_index_tranche_contract(&self) -> Option<CreditIndexTrancheContract> {
        None
    }

    /// Return the single-name CDS curve, protection currency, and maturity
    /// binding for regulatory CSR quote routing.
    ///
    /// All other instruments return `None`.
    fn single_name_cds_binding(&self) -> Option<SingleNameCdsBinding<'_>> {
        None
    }

    /// Validate that the cashflow exporter can decompose this instrument
    /// under `model`.
    ///
    /// The exporter lists the instrument's value as a static sum of discounted
    /// flows. An instrument whose value under `model` depends on a future
    /// decision (an exercise, a return floor) rejects the export here, so the
    /// caller is told to request the model price instead. The ordinary dated-cash
    /// implementation supports discounting. A credit model must supply its own attribution.
    ///
    /// # Arguments
    ///
    /// * `model` - Pricing model the decomposition would reconcile to.
    ///
    /// # Errors
    ///
    /// A validation error saying why the flows cannot carry the value.
    fn validate_cashflow_export(&self, model: ModelKey) -> finstack_quant_core::Result<()> {
        if model != ModelKey::Discounting {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} has no model-specific cashflow decomposition for {model}",
                self.id()
            )));
        }
        Ok(())
    }

    /// Discount source assigned by the product to its static native cash schedule.
    /// A product with modeled or multi-currency components supplies its own
    /// export terms instead. The default provides no static decomposition.
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        None
    }

    /// Paired Monte Carlo spot finite-difference estimator using shared draws
    /// (`models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate`).
    ///
    /// Stochastic instruments that support exact paired spot-stencil replay
    /// override this method so generic finite-difference calculators
    /// (`GenericFdDelta`, `GenericFdGamma`) publish paired means together with
    /// Student-t 95% confidence bounds and CRN variance-reduction diagnostics
    /// (Rec 11 Cl. 4). The default returns `Ok(None)`.
    ///
    /// # Arguments
    ///
    /// * `_market` - Immutable market snapshot at the valuation date.
    /// * `_as_of` - Effective valuation date.
    /// * `_model` - Active pricing model selected for the valuation.
    /// * `_bump_fraction` - Relative spot bump fraction in `(0, 1)`.
    /// * `_unit` - Spot sensitivity order (`CurrencyPerSpot` or `CurrencyPerSpotSquared`).
    ///
    /// # Errors
    ///
    /// Returns a validation or model error if the paired estimator rejects the
    /// requested stencil or simulation inputs.
    fn paired_mc_spot_greek(
        &self,
        _market: &MarketContext,
        _as_of: Date,
        _model: ModelKey,
        _bump_fraction: f64,
        _unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>,
    > {
        Ok(None)
    }

    /// Model-aware cashflow export terms used by [`instrument_cashflows`](crate::instruments::cashflow_export::instrument_cashflows).
    ///
    /// Products whose cashflow decomposition depends on the selected model
    /// (e.g. `Black76` vs `StaticReplication`, `Normal`, or `HullWhite1F`)
    /// override this method so cashflow export always matches the selected
    /// valuation model instead of silently mixing methods. The default delegates
    /// to [`Self::cashflow_export_terms`].
    ///
    /// # Arguments
    ///
    /// * `market` - Market the flows are projected in.
    /// * `as_of` - Effective valuation date the exported flows are discounted to.
    /// * `_model` - Pricing model validated by [`Self::validate_cashflow_export`].
    ///
    /// # Errors
    ///
    /// Propagates the schedule projection error.
    fn cashflow_export_terms_for_model(
        &self,
        market: &MarketContext,
        as_of: Date,
        _model: ModelKey,
    ) -> finstack_quant_core::Result<crate::instruments::cashflow_export::CashflowExportTerms> {
        self.cashflow_export_terms(market, as_of)
    }

    /// The flows and discounting the cashflow exporter decomposes this
    /// instrument with.
    ///
    /// The default exports a single-currency schedule when the product supplies
    /// its static cash discount curve. Instruments override it to export a projected
    /// schedule, to discount each leg currency on its own curve, or to stamp
    /// inflation index ratios on the rows; see
    /// [`CashflowExportTerms`](crate::instruments::cashflow_export::CashflowExportTerms).
    ///
    /// # Arguments
    ///
    /// * `market` - Market the flows are projected in.
    /// * `as_of` - Effective valuation date the exported flows are discounted
    ///   to.
    ///
    /// # Errors
    ///
    /// Propagates the schedule projection error.
    fn cashflow_export_terms(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<crate::instruments::cashflow_export::CashflowExportTerms> {
        if self.cashflow_discount_curve().is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} has no model-specific cashflow decomposition with an assigned native discount curve",
                self.id()
            )));
        }
        Ok(
            crate::instruments::cashflow_export::CashflowExportTerms::from_schedule(
                self.cashflow_schedule(market, as_of)?,
            ),
        )
    }

    /// Price a contractual row under the product's ordinary discounting model.
    ///
    /// # Arguments
    ///
    /// * `flow` - A source row carrying its signed contractual Money and payment date.
    /// * `discount` - The native-currency discount source assigned by the product.
    /// * `as_of` - Effective valuation date for entitlement and relative discounting.
    ///
    /// # Errors
    ///
    /// Propagates discount source or monetary arithmetic errors.
    fn discounted_cashflow(
        &self,
        flow: &finstack_quant_core::cashflow::CashFlow,
        discount: &dyn finstack_quant_core::market_data::traits::Discounting,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Money>> {
        if !flow.get_kind().is_cash_settlement()
            || flow.get_date() < as_of
            || (flow.get_date() == as_of && !self.includes_cashflows_on(as_of)?)
        {
            return Ok(None);
        }
        finstack_quant_core::cashflow::npv(
            discount,
            as_of,
            &[(flow.get_date(), flow.get_amount())],
            true,
        )
        .map(Some)
    }

    /// Return the selected hazard model's decomposition of promised cash and default recovery.
    ///
    /// `None` means that the hazard model's price carries no default loss, as at a
    /// quoted OAS, so each row's value is its discounted cashflow.
    ///
    /// # Arguments
    ///
    /// * `market` - The same projection, discount and issuer hazard snapshot used by the pricer.
    /// * `as_of` - The effective model valuation and conditional survival date.
    /// * `schedule` - Source rows in export order, including excluded cash and balance events.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the instrument cannot attribute its credit price.
    fn credit_cashflow_attribution(
        &self,
        market: &MarketContext,
        as_of: Date,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    ) -> finstack_quant_core::Result<Option<crate::instruments::cashflow_export::CreditAttribution>>
    {
        let _ = (market, as_of, schedule);
        Err(finstack_quant_core::Error::Validation(format!(
            "{} has no model-specific credit cashflow decomposition",
            self.id()
        )))
    }

    /// Calculate unpaid cash interest earned through a financial reporting cutoff.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Instrument's original holder-view schedule and observation snapshot,
    ///   including principal postings and any resolved rate components.
    /// * `date` - Cutoff after same-day settlements. Capitalized or unposted PIK is excluded.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the instrument supplies no earning basis, its
    /// schedule omits required rate or accrual data, or the coupon currencies conflict.
    fn earned_cash_interest(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        date: Date,
    ) -> finstack_quant_core::Result<Money> {
        let _ = (schedule, date);
        Err(finstack_quant_core::Error::Validation(format!(
            "instrument '{}' states no contractual accrual terms",
            self.id()
        )))
    }

    /// Rebuild the instrument for a rate scenario when its projected
    /// cashflows respond to rates.
    ///
    /// Rate-risk metrics (DV01, bucketed DV01) reprice the returned
    /// instrument in the bumped market instead of `self`. Agency mortgage
    /// instruments override this to shift their prepayment speed with the
    /// refinancing incentive implied by the bumped discount curve, so their
    /// DV01 captures prepayment (negative-convexity) risk. The default returns
    /// `Ok(None)`: cashflows do not depend on the rate scenario and `self` is
    /// repriced unchanged.
    ///
    /// # Arguments
    ///
    /// * `base` - Unbumped market the instrument is valued in.
    /// * `bumped` - Market after the rate bump; compared with `base` to derive
    ///   the rate shift that drives any behavioural change.
    /// * `as_of` - Valuation date at which the rate shift is measured.
    ///
    /// # Errors
    ///
    /// Returns an error when the curves needed to measure the rate shift are
    /// missing or the rebuilt instrument cannot be constructed.
    fn rate_risk_rebuild(
        &self,
        base: &MarketContext,
        bumped: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Box<dyn Instrument>>> {
        let _ = (base, bumped, as_of);
        Ok(None)
    }
}
